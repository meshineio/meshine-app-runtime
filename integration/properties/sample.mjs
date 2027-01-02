// Runs the Remote Control sample on a desktop that only has audio. The Go test relays each call.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { initSync, Session } from '../../bindings/js/dist/meshine_runtime.js'
import { openPropertyApp } from '../../bindings/js/index.js'

initSync({ module: readFileSync('bindings/js/dist/meshine_runtime_bg.wasm') })
const replies = createInterface({ input: process.stdin })
const lines = replies[Symbol.asyncIterator]()
const manifest = JSON.parse((await lines.next()).value)
const key_exchange = manifest.api.key_exchange
let queue = Promise.resolve()
let edited = false
await new Promise((resolve, reject) => {
  const close = openPropertyApp({
    id: 'remote-control',
    open: async () => new Session(),
    host: {
      capabilities: async () => [
        { id: 'remote-control', enabled: true, manifest: true },
        { id: 'audio', enabled: true, key_exchange },
        { id: 'audio-volume', enabled: true, key_exchange },
      ],
      manifest: async () => manifest,
      invoke: (_, route, payload) => queue = queue.then(async () => {
        console.log(JSON.stringify({ route, payload }))
        return JSON.parse((await lines.next()).value)
      }),
    },
    onState: ({ status, tree, allow, send }) => {
      if (status === 'failed') reject(new Error('Access ended'))
      if (status === 'consent') allow()
      if (status !== 'ready') return
      const [volume, mute, ...others] = tree.Column
      assert.deepEqual(others, [])
      assert.equal(volume.Slider.label, 'Volume: 50%')
      if (!edited) {
        edited = true
        assert.equal(mute.Switch.value, false)
        send({ op: 'edit', model: 'sound.muted', value: true })
      } else if (!mute.Switch.status) {
        assert.equal(mute.Switch.value, true)
        close()
        resolve()
      }
    },
  })
})
await queue
replies.close()
