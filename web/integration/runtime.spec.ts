import { readFileSync } from 'node:fs'
import { mount } from '@vue/test-utils'
import { h, shallowRef } from 'vue'
import { expect, test } from 'vitest'
import { initSync, Session } from '../dist/runtime/meshine_runtime.js'
import { RuntimeTree, type RuntimeNode } from '../src/vue/RuntimeTree'

initSync({ module: readFileSync('dist/runtime/meshine_runtime_bg.wasm') })

function screen(name: string) {
  const session = new Session()
  const tree = shallowRef<RuntimeNode>()
  const send = (command: object) => {
    const response = JSON.parse(session.send(JSON.stringify(command)))
    if (response.error) throw new Error(response.error)
    tree.value = response.tree
  }
  const yaml = readFileSync(`../runtime/examples/${name}.yaml`, 'utf8')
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
