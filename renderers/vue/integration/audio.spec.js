import { readFileSync } from 'node:fs'
import { nextTick } from 'vue'
import { expect, test, vi } from 'vitest'
import { initSync, Session } from '../../../bindings/js/dist/meshine_runtime.js'
import { mountMixer } from '../audio/mixer'
import html from '../audio/index.html?raw'

test('audio edits survive mute updates and recover from conflicts and rejection', async () => {
  initSync({ module: readFileSync('../../bindings/js/dist/meshine_runtime_bg.wasm') })
  document.body.innerHTML = html.split('<script')[0]
  const session = new Session()
  vi.useFakeTimers()
  const app = mountMixer(session)
  const screen = document.querySelector('#screen')
  const output = document.querySelector('#state')
  function edit(value, selector = '#screen input') {
    const slider = document.querySelector(selector)
    slider.value = value
    slider.dispatchEvent(new Event('input'))
  }
  try {
    await vi.runAllTimersAsync()
    edit(55)
    edit(80)
    screen.querySelector('button').click()
    await nextTick()
    expect(screen.textContent).toContain('Volume: 80%')
    expect(screen.textContent).toContain('Sound is muted')
    expect(output.value).toBe('35% · muted')
    await vi.runAllTimersAsync()
    expect(output.value).toBe('80% · muted')

    edit(60)
    edit(10, '#external')
    await vi.runAllTimersAsync()
    expect(screen.textContent).toContain('Volume: 10%')
    expect(screen.textContent).toContain('Value changed elsewhere')

    document.querySelector('#reject').checked = true
    edit(40)
    await vi.runAllTimersAsync()
    expect(screen.textContent).toContain('The provider rejected this change')
    edit(90)
    await vi.runAllTimersAsync()
    expect(output.value).toBe('90% · muted')
    expect(screen.querySelector('[role=alert]')).toBeNull()
  } finally {
    app.unmount()
    session.free()
    vi.useRealTimers()
    document.body.innerHTML = ''
  }
})
