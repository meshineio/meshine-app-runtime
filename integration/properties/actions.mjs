// Runs an app against Remote Control's volume and mute services. The Go test relays each call.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { initSync, Session } from '../../bindings/js/dist/meshine_runtime.js'
import { openPropertyApp } from '../../bindings/js/index.js'

initSync({ module: readFileSync('bindings/js/dist/meshine_runtime_bg.wasm') })
const replies = createInterface({ input: process.stdin })
const lines = replies[Symbol.asyncIterator]()
const button = (action, condition) => ({
  type: 'button', if: condition, id: action, text: action, on: { click: `sound.${action}()` },
})
let show
const shown = text => new Promise(resolve => {
  show = state => {
    if (state.status === 'failed') throw new Error('Access ended')
    if (state.status === 'consent') {
      assert.equal(state.permission, 'read audio and run its actions, and read and change audio-volume')
      state.allow()
    }
    if (state.status === 'ready' && state.tree.Column[0]?.Button.text === text) {
      // This desktop has no brightness control.
      assert.deepEqual(state.tree.Column.slice(1).map(node => node.Slider.model), ['output.volume'])
      resolve(state)
    }
  }
})
let first = shown('mute')
let queue = Promise.resolve()
const close = openPropertyApp({
  id: 'controls',
  open: async () => new Session(),
  host: {
    capabilities: async () => [
      { id: 'controls', enabled: true, manifest: true, requires: ['audio', 'audio-volume'] },
      { id: 'audio', enabled: true, key_exchange: 'com.deskconn.remotecontrol.key.exchange' },
      { id: 'audio-volume', enabled: true, key_exchange: 'com.deskconn.remotecontrol.key.exchange' },
    ],
    manifest: async () => ({
      app: { id: 'controls' }, optional: ['brightness'], entry_screen: 'main',
      uses: { sound: 'io.meshine.mute/1', output: 'io.meshine.audio/1', display: 'io.meshine.display/1' },
      screens: { main: { id: 'main', body: {
        type: 'column', children: [
          button('mute', 'not sound.muted'), button('unmute', 'sound.muted'),
          { type: 'slider', model: 'output.volume', min: 0, max: 100 },
          { type: 'slider', model: 'display.brightness', min: 0, max: 100 },
        ],
      } } },
    }),
    invoke: (_, route, payload) => queue = queue.then(async () => {
      console.log(JSON.stringify({ route, payload }))
      return JSON.parse((await lines.next()).value)
    }),
  },
  onState: state => show(state),
})
for (const [action, next] of [['mute', 'unmute'], ['unmute', 'mute']]) {
  const { send } = await first
  first = shown(next)
  send({ op: 'click', id: action })
}
await first
await queue
close()
replies.close()
