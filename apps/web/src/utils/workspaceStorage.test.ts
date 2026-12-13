import assert from 'node:assert/strict'
import { describe, it } from 'node:test'
import { defaultWorkspace, loadWorkspace, saveWorkspace } from './workspaceStorage'

describe('workspaceStorage', () => {
  it('round-trips prefs via localStorage mock', () => {
    const store = new Map<string, string>()
    const g = globalThis as unknown as {
      localStorage: Storage
    }
    g.localStorage = {
      getItem: (k) => store.get(k) ?? null,
      setItem: (k, v) => {
        store.set(k, v)
      },
      removeItem: (k) => {
        store.delete(k)
      },
      clear: () => store.clear(),
      key: () => null,
      length: 0,
    }

    const prefs = {
      ...defaultWorkspace,
      timeframe: '15m' as const,
      followMarket: false,
      rightWidth: 360,
    }
    saveWorkspace(prefs)
    const loaded = loadWorkspace()
    assert.equal(loaded.timeframe, '15m')
    assert.equal(loaded.followMarket, false)
    assert.equal(loaded.rightWidth, 360)
    assert.equal(loaded.overlays.ema9, true)
  })

  it('dedupe-safe defaults on corrupt JSON', () => {
    const store = new Map<string, string>([['optiondesk.workspace.v1', '{not-json']])
    const g = globalThis as unknown as { localStorage: Storage }
    g.localStorage = {
      getItem: (k) => store.get(k) ?? null,
      setItem: () => undefined,
      removeItem: () => undefined,
      clear: () => undefined,
      key: () => null,
      length: 0,
    }
    const loaded = loadWorkspace()
    assert.equal(loaded.timeframe, defaultWorkspace.timeframe)
  })
})
