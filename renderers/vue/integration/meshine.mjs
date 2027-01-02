import assert from 'node:assert/strict'
import { readFileSync, writeFileSync } from 'node:fs'
import { parse } from 'yaml'
import { initSync, Session } from '../../../bindings/js/dist/meshine_runtime.js'
import { sendRuntime } from '../../../bindings/js/index.js'

initSync({ module: readFileSync('../../bindings/js/dist/meshine_runtime_bg.wasm') })

// Replay the results of the isolated daemon calls from manifest_test.go.
async function example(name, alias, snapshot, run) {
  const wasm = new Session()
  const trace = []
  const session = {
    send(input) {
      const output = wasm.send(input)
      trace.push([JSON.parse(input), JSON.parse(output)])
      return output
    },
  }
  const service = parse(readFileSync(`../../examples/runtime/${name === 'volume' ? 'audio' : name}.service.yaml`, 'utf8'))
  const id = 'runtime-' + name
  try {
    const bundle = JSON.parse(readFileSync(`${process.env.BUNDLES}/${id}.json`))
    const load = grants => sendRuntime(session, { op: 'load_bundle', id, bundle, grants })
    assert.throws(() => load({}), /approved grants/)
    const first = load({ [alias]: { service, snapshot } })
    run(first.tree, command => {
      const response = sendRuntime(session, command)
      assert.equal(response.error, undefined)
      return response
    })
  } finally {
    wasm.free()
    writeFileSync(`${process.env.BUNDLES}/${name}.trace`, JSON.stringify(trace))
  }
}

await example('volume', 'audio', { volume: 20 }, (tree, send) => {
  const model = 'audio.volume'
  assert.equal(tree.Column[0].Slider.status, 'Stale')
  send({ op: 'observe', model, value: 20, revision: 4 })
  const [write] = send({ op: 'edit', model, value: 80 }).writes
  assert.equal(write.value, 80)
  send({ op: 'disconnect', model })
  send({ op: 'observe', model, value: 35, revision: 1 })
  const late = send({ op: 'finish_write', id: write.id, result: { Ok: [80, 5] } })
  assert.equal(late.tree.Column[1].Text, 'Volume: 35%')
})

await example('directory', 'files', {}, (_, send) => {
  const [call] = send({ op: 'click', id: 'home' }).calls
  assert.deepEqual(call.args, ['/', 0])
  const page = { path: '/', entries: [{ name: 'Music', path: '/Music' }], next: 1, more: true }
  const done = send({ op: 'finish_call', id: call.id, result: { Ok: page } })
  assert.equal(done.tree.Column[2].Keyed.key, '/Music')
  const [next] = send({ op: 'click', id: 'next' }).calls
  const failed = send({ op: 'finish_call', id: next.id, result: { Err: 'Offline' } })
  assert.equal(failed.tree.Column[2].Text, 'Offline')
  assert.deepEqual(send({ op: 'render' }).calls, [])
  const [retry] = send({ op: 'click', id: 'next' }).calls
  const oversized = send({ op: 'finish_call', id: retry.id, result: { Ok: '€'.repeat(400000) } })
  assert.equal(oversized.tree.Column[2].Text, 'Result unavailable')
})

await example('sensor', 'sensor', { temperature: 19, online: true, stale: false }, (tree, send) => {
  assert.equal(tree.Column[0].Text, 'Temperature: 19 °C')
  const sample = (online, temperature) => send({
    op: 'snapshot', alias: 'sensor', values: { online, stale: !online, temperature },
  }).tree.Column[0].Text
  assert.equal(sample(false, 19), 'Offline')
  assert.equal(sample(true, 22), 'Temperature: 22 °C')
})

const samples = JSON.parse(readFileSync(`${process.env.BUNDLES}/processes.samples`))
await example('processes', 'processes', samples[0], (tree, send) => {
  assert.equal(tree.Column[0].Text, `Processes: ${samples[0].total}`)
  for (const values of samples.slice(1)) {
    const response = send({ op: 'snapshot', alias: 'processes', values })
    assert.deepEqual(response.calls, [])
    assert.deepEqual(response.writes, [])
    const text = values.online ? `Processes: ${values.total}` : 'Resource Monitor unavailable'
    assert.deepEqual(response.tree, { Column: [{ Text: text }] })
  }
})

{
  const { manifest, capabilities } = JSON.parse(readFileSync(`${process.env.BUNDLES}/gallery.json`))
  assert.deepEqual(manifest.uses, {})
  const session = new Session()
  assert.deepEqual(sendRuntime(session, { op: 'request_access', id: 'gallery', capabilities }).access, [])
  const loaded = sendRuntime(session, { op: 'load_bundle', id: 'gallery', bundle: manifest, providers: {} })
  assert.equal(loaded.properties_ready, true)
  assert.equal(loaded.title, 'Widget Gallery')
  session.free()
}
