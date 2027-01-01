import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { sendRuntime } from './index.js'
import { initSync, Session } from './dist/meshine_runtime.js'

const read = path => readFileSync(new URL(path, import.meta.url))
initSync({ module: read('./dist/meshine_runtime_bg.wasm') })
const trace = JSON.parse(read('../../runtime/fixtures/counter.json'))
const yaml = read('../../examples/runtime/counter.yaml').toString()
for (let i = 0; i < 10; i++) {
  const session = new Session()
  try {
    const send = command => JSON.parse(session.send(JSON.stringify(command)))
    assert.ok(send({ op: 'load', yaml: 'invalid' }).error)
    assert.deepEqual(sendRuntime(session, { op: 'load', yaml }).tree, trace[0][1])
    for (const [command, expected] of trace) {
      assert.deepEqual(send(command), typeof expected === 'string'
        ? { error: expected }
        : { tree: expected, calls: [], writes: [] })
    }
  } finally {
    session.free()
  }
}
