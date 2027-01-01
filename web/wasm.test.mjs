import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { initSync, Session } from './dist/runtime/meshine_runtime.js'

const read = path => readFileSync(new URL(path, import.meta.url))
initSync({ module: read('./dist/runtime/meshine_runtime_bg.wasm') })
const trace = JSON.parse(read('../runtime/fixtures/counter.json'))
const yaml = read('../runtime/examples/counter.yaml').toString()
for (let i = 0; i < 10; i++) {
  const session = new Session()
  try {
    const send = command => JSON.parse(session.send(JSON.stringify(command)))
    assert.ok(send({ op: 'load', yaml: 'invalid' }).error)
    assert.deepEqual(send({ op: 'load', yaml }).tree, trace[0][1])
    for (const [command, expected] of trace) {
      assert.deepEqual(send(command), typeof expected === 'string'
        ? { error: expected }
        : { tree: expected, calls: [], writes: [] })
    }
  } finally {
    session.free()
  }
}
