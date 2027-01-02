import { readFileSync } from 'node:fs'
import { mount } from '@vue/test-utils'
import { h, shallowRef } from 'vue'
import { expect, test } from 'vitest'
import { initSync, Session } from '../../../bindings/js/dist/meshine_runtime.js'
import { manifestIcons } from '../src/icons'
import { RuntimeTree, type RuntimeNode } from '../src/RuntimeTree'

initSync({ module: readFileSync('../../bindings/js/dist/meshine_runtime_bg.wasm') })

function screen(name: string) {
  const session = new Session()
  const tree = shallowRef<RuntimeNode>()
  const send = (command: object) => {
    const response = JSON.parse(session.send(JSON.stringify(command)))
    if (response.error) throw new Error(response.error)
    tree.value = response.tree
  }
  const yaml = readFileSync(`../../examples/runtime/${name}.yaml`, 'utf8')
  send({ op: 'load', yaml })
  const view = mount({ render: () => h(RuntimeTree, { tree: tree.value!, onCommand: send }) })
  return { view, send, session }
}

test('counter routes clicks to Rust', async () => {
  const { view, session } = screen('counter')
  try {
    expect(view.find('span').text()).toBe('Count: 0')
    await view.get('button').trigger('click')
    expect(view.find('span').text()).toBe('Count: 1')
  } finally {
    view.unmount()
    session.free()
  }
})

test('the gallery draws every widget and edits its state', async () => {
  const { view, session } = screen('../gallery/screens/home')
  try {
    expect(view.text()).toContain('Hello, world!')
    expect(view.get('img').attributes('src')).toMatch(/^data:image\/png;base64,/)
    expect(view.findAll('svg path').length).toBeGreaterThan(1)
    await view.get('input[type=range]').setValue(55)
    expect(view.text()).toContain('Level: 55')
    expect(view.get('progress').element.value).toBe(55)
    await view.get('input[role=switch]').setValue(false)
    expect(view.get<HTMLInputElement>('input[role=switch]').element.checked).toBe(false)
    await view.get('select').setValue('2')
    expect(view.get('select').element.value).toBe('2')

    const press = (text: string) => view.findAll('button').find(b => b.text() === text)!.trigger('click')
    await press('Add three')
    expect(view.get('[role=alertdialog]').text()).toContain('Add three to the count?')
    expect(view.text()).toContain('Add one (0 of 5)')
    await press('Cancel')
    expect(view.find('[role=alertdialog]').exists()).toBe(false)
    await press('Add three')
    await press('Add three')
    expect(view.text()).toContain('Add one (3 of 5)')
    await press('Second: 0')
    expect(view.text()).toContain('First: 0')
    expect(view.text()).toContain('Second: 1')
  } finally {
    view.unmount()
    session.free()
  }
})

test('reordering preserves the button element and picks up its current price', async () => {
  const { view, send, session } = screen('list')
  try {
    const apple = view.get('button').element
    send({ op: 'update', name: 'items', value: [
      { id: 'Pear', name: 'Pear', price: 2, available: true },
      { id: 'Apple', name: 'Apple', price: 6, available: true },
    ] })
    await view.vm.$nextTick()
    const moved = view.findAll('button')[1]
    expect(moved.element).toBe(apple)
    await moved.trigger('click')
    expect(view.text()).toContain('Total: 6')
    expect(view.text()).toContain('Free delivery')
  } finally {
    view.unmount()
    session.free()
  }
})

test('focus follows a button when a conditional sibling appears', async () => {
  const tree = (ids: string[]) => ({
    Column: ids.map(id => ({ Button: { id, text: id, disabled: false } })),
  })
  const view = mount(RuntimeTree, { props: { tree: tree(['B', 'C']) }, attachTo: document.body })
  try {
    view.get('button').element.focus()
    await view.setProps({ tree: tree(['A', 'B', 'C']) })
    expect(document.activeElement?.textContent).toBe('B')
    await view.findAll('button')[1].trigger('click')
    expect(view.emitted('command')).toEqual([[{ op: 'click', id: 'B' }]])
  } finally {
    view.unmount()
  }
})

test('a running action disables its button and a failure shows below it', async () => {
  const button = { id: 'go', text: 'Go', disabled: false }
  const view = mount(RuntimeTree, { props: { tree: { Button: { ...button, status: 'Pending' } } } })
  expect(view.get('button').element.disabled).toBe(true)
  await view.setProps({ tree: { Button: { ...button, status: { Error: 'Jammed' } } } })
  expect(view.get('button').element.disabled).toBe(false)
  expect(view.get('[role=alert]').text()).toBe('Jammed')
  view.unmount()
})

test('a button fills a grid cell but not a column', () => {
  const button = (id: string): RuntimeNode => ({ Button: { id, text: id, disabled: false } })
  const tree: RuntimeNode = { Column: [
    button('a'), { Grid: { columns: 2, children: [button('b'), { Keyed: { key: 'c', child: button('c') } }] } },
  ] }
  const view = mount(RuntimeTree, { props: { tree } })
  expect(view.findAll('button').map(b => b.element.style.width)).toEqual(['', '100%', '100%'])
  view.unmount()
})

test('a square grid makes tiles and lets a widget span columns', () => {
  const button = (id: string): RuntimeNode => ({ Button: { id, text: id, disabled: false } })
  const tree: RuntimeNode = { Grid: { columns: 2, square: true, children: [{ Component: { id: 'c', child: button('a') } }, { Text: 'wide' }], spans: [1, 2] } }
  const view = mount(RuntimeTree, { props: { tree } })
  const cells = [...view.element.children] as HTMLElement[]
  expect(cells.map(c => c.style.gridColumn)).toEqual(['', 'span 2'])
  expect(view.get('button').element.style.flexGrow).toBe('1')
  view.unmount()
})

test('cards and buttons fill their tile', () => {
  const tree: RuntimeNode = { Grid: { columns: 2, square: true, children: [
    { Button: { id: 'a', text: 'a', icon: 'lock', disabled: false } }, { Keyed: { key: 'k', child: { Card: [{ Icon: 'lock' }, { Text: 'b' }] } } },
  ] } }
  const view = mount(RuntimeTree, { props: { tree } })
  const cards = view.findAll<HTMLElement>('.card')
  expect(cards.map(c => c.text())).toEqual(['a', 'b'])
  expect(view.findAll('svg').map(i => i.attributes('width'))).toEqual(['32', '32'])
  expect(cards[1].element.style.height).toBe('100%')
  expect(cards[1].element.parentElement!.style.height).toBe('100%')
  view.unmount()
})

test('a switch and a select show their status', async () => {
  const tree = (value: boolean, selected: number, status?: 'Stale' | 'Pending' | { Error: string }): RuntimeNode => ({ Column: [
    { Switch: { id: 0, model: 'fan.on', label: 'On', value, status } },
    { Select: {
      id: 1, model: 'fan.mode', label: 'Mode', selected, status,
      options: [{ label: 'Quiet', value: 'quiet' }, { label: 'Fast', value: 'fast' }],
    } },
  ] })
  const view = mount(RuntimeTree, { props: { tree: tree(false, 0, 'Stale') } })
  const toggle = view.get<HTMLInputElement>('input').element
  const select = view.get<HTMLSelectElement>('select').element
  // Otherwise it takes a whole line of a row.
  expect(select.parentElement!.parentElement!.style.maxWidth).toBe('320px')
  expect([toggle.disabled, select.disabled]).toEqual([true, true])
  await view.setProps({ tree: tree(true, 1, 'Pending') })
  expect([toggle.disabled, toggle.checked, select.value]).toEqual([false, true, '1'])
  await view.setProps({ tree: tree(false, 0, { Error: 'Jammed' }) })
  expect([toggle.checked, select.value]).toEqual([false, '0'])
  expect(view.findAll('[role=alert]')).toHaveLength(2)
  view.unmount()
})

test('named icons are exactly icons/names.txt', () => {
  const names = readFileSync('../../icons/names.txt', 'utf8').split('\n')
    .filter(line => !line.startsWith('#')).flatMap(line => line.split(' ')).filter(Boolean)
  expect(Object.keys(manifestIcons)).toEqual(names)
})

test('only the slider thumb is limited to the edit range', () => {
  const tree: RuntimeNode = {
    Slider: { id: 0, model: 'audio.volume', min: 0, max: 80, value: 90, status: 'Ready' },
  }
  const view = mount(RuntimeTree, { props: { tree } })
  expect(view.get('input').element.value).toBe('80')
  expect(view.get('input').attributes('aria-valuetext')).toBe('90')
  view.unmount()
})

test('slider focus follows the template even with repeated models', async () => {
  const tree = (ids: number[]): RuntimeNode => ({
    Column: ids.map(id => ({
      Slider: { id, model: 'audio.volume', min: 0, max: 100, value: 20, status: 'Ready' },
    })),
  })
  const view = mount(RuntimeTree, { props: { tree: tree([1, 2]) }, attachTo: document.body })
  try {
    view.get('input').element.focus()
    await view.setProps({ tree: tree([0, 1, 2]) })
    expect(document.activeElement).toBe(view.findAll('input')[1].element)
  } finally {
    view.unmount()
  }
})

test('oversized and deep snapshots deactivate stale controls', async () => {
  const { sendRuntime } = await import('../../../bindings/js/index.js')
  const session = new Session()
  try {
    const service = { id: 'files/1', properties: { entries: { type: 'list' } } }
    const values = { entries: ['a'] }
    const yaml = 'state: {n: 0}\nbody: {type: button, id: go, text: Go, on: {click: n += 1}}'
    sendRuntime(session, { op: 'load', yaml, grants: { files: { service, snapshot: values } } })
    let deep: unknown = []
    for (let i = 0; i < 140; i++) deep = [deep]
    for (const bad of [['€'.repeat(400000)], deep]) {
      expect(() => sendRuntime(session, { op: 'snapshot', alias: 'files', values: { entries: bad } })).toThrow()
      expect(() => sendRuntime(session, { op: 'click', id: 'go' })).toThrow()
      sendRuntime(session, { op: 'snapshot', alias: 'files', values })
      expect(sendRuntime(session, { op: 'click', id: 'go' }).tree.Button.id).toBe('go')
    }
  } finally {
    session.free()
  }
})

test('a deeply nested result still ends loading', async () => {
  const { sendRuntime } = await import('../../../bindings/js/index.js')
  const session = new Session()
  try {
    const yaml = readFileSync('../../examples/runtime/directory.yaml', 'utf8')
    const service = { id: 'files/1', methods: { list: { args: ['string', 'integer'], result: 'object' } } }
    sendRuntime(session, { op: 'load', yaml, grants: { files: { service, snapshot: {} } } })
    const [call] = sendRuntime(session, { op: 'click', id: 'home' }).calls
    let deep: unknown = []
    for (let i = 0; i < 140; i++) deep = [deep]
    const result = sendRuntime(session, { op: 'finish_call', id: call.id, result: { Ok: deep } })
    expect(result.tree.Column[2].Text).toBe('Result unavailable')
  } finally {
    session.free()
  }
})

if (process.env.BUNDLES) {
  test('process count disappears when access is revoked and returns after recovery', async () => {
    const read = (ext: string) => JSON.parse(readFileSync(`${process.env.BUNDLES}/processes.${ext}`, 'utf8'))
    const samples = read('samples')
    const steps = read('trace').filter(([, response]: [object, { tree?: RuntimeNode }]) => response.tree)
    const view = mount(RuntimeTree, { props: { tree: { Column: [] } } })
    try {
      expect(steps).toHaveLength(3)
      for (const [i, [, response]] of steps.entries()) {
        await view.setProps({ tree: response.tree })
        expect(view.text()).toBe(i === 1 ? 'Resource Monitor unavailable' : `Processes: ${samples[i].total}`)
      }
      expect(view.emitted('command')).toBeUndefined()
    } finally {
      view.unmount()
    }
  })
}
