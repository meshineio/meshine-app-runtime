import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { initSync, Session } from '../../bindings/js/dist/meshine_runtime.js'
import { completeProperty, sendRuntime } from '../../bindings/js/index.js'

initSync({ module: readFileSync('bindings/js/dist/meshine_runtime_bg.wasm') })
const session = new Session()
const replies = createInterface({ input: process.stdin })
const lines = replies[Symbol.asyncIterator]()
const model = 'audio.volume'
const routes = new Map([[model, async payload => {
  console.log(JSON.stringify(payload))
  return JSON.parse((await lines.next()).value)
}]])
try {
  const send = command => sendRuntime(session, command)
  send(JSON.parse(readFileSync('integration/properties/load.json')))
  for (const [value, expected] of [[null, 50], [75, 75], [90, 25]]) {
    const response = send(value === null ? { op: 'poll_property', model } : { op: 'edit', model, value })
    const done = send(await completeProperty(response.properties[0], routes))
    const slider = done.tree.Slider
    assert.equal(slider.value, expected)
    if (expected === 25) assert.ok(slider.status.Error)
    else assert.equal(slider.status, 'Ready')
  }
} finally {
  replies.close()
  session.free()
}
