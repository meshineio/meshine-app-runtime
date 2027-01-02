import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { initSync, Session } from '../../bindings/js/dist/meshine_runtime.js'
import { completeProperty, propertyRoutes, sendRuntime } from '../../bindings/js/index.js'

initSync({ module: readFileSync('bindings/js/dist/meshine_runtime_bg.wasm') })
const session = new Session()
const replies = createInterface({ input: process.stdin })
const lines = replies[Symbol.asyncIterator]()
try {
  const send = command => sendRuntime(session, command)
  send({ op: 'request_access', id: 'controls', capabilities: [
    { id: 'controls', enabled: true, manifest: true, requires: ['audio-volume'] },
    { id: 'audio-volume', enabled: true, key_exchange: 'com.deskconn.remotecontrol.key.exchange' },
  ] })
  const providers = { 'com.deskconn.remotecontrol.runtime.describe': JSON.parse((await lines.next()).value) }
  const initial = send({ ...JSON.parse(readFileSync('integration/properties/load.json')), providers })
  const routes = propertyRoutes(initial, async (capability, route, payload) => {
    console.log(JSON.stringify({ capability, route, payload }))
    return JSON.parse((await lines.next()).value)
  })
  const [model] = routes.keys()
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
