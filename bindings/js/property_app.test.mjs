import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { mock } from 'node:test'
import { openPropertyApp } from './index.js'
import { initSync, Session } from './dist/meshine_runtime.js'

const read = path => readFileSync(new URL(path, import.meta.url))
initSync({ module: read('./dist/meshine_runtime_bg.wasm') })
mock.timers.enable({ apis: ['setInterval'] })
const settle = () => new Promise(resolve => setImmediate(resolve))

function run(name = 'app') {
  const fixture = JSON.parse(read(`../../integration/properties/${name}.json`))
  const test = { fixture, state: undefined, reads: 0, writes: 0, freed: 0, sample: fixture.sample ?? { epoch: 'a', revision: 1, value: 20 } }
  test.close = openPropertyApp({
    id: fixture.id,
    async open() {
      const session = new Session()
      return { send: input => session.send(input), free() { test.freed++; session.free() } }
    },
    host: {
      capabilities: async () => fixture.capabilities,
      manifest: async () => fixture.manifest,
      async invoke(keyExchange, procedure, payload) {
        if (test.offline) throw new Error('Timed out')
        assert.equal(keyExchange, 'org.example.climate.key.exchange')
        if (procedure === 'org.example.climate.runtime.describe') return fixture.catalog
        assert.equal(procedure, fixture.sample ? 'org.example.climate.status.snapshot' : 'org.example.climate.target.property')
        if (payload) {
          test.writes++
          test.sample = { epoch: 'a', revision: test.sample.revision + 1, value: payload.value }
        } else test.reads++
        return test.sample
      },
    },
    onState(state) { test.state = state },
  })
  return test
}

// A malformed first reply never appears as a reading.
const app = run()
const { sample } = app
app.sample = { epoch: 'a' }
await settle()
assert.equal(app.state.capability, 'climate')
assert.equal(app.state.writable, true)
assert.equal(app.reads, 0)
app.state.allow()
await settle()
assert.equal(app.reads, 1)
assert.equal(app.state.status, 'loading')
app.sample = sample
mock.timers.tick(2000)
await settle()
assert.equal(app.state.tree.Slider.value, 20)
app.state.send({ op: 'edit', model: 'room.target', value: 25 })
await settle()
assert.equal(app.state.tree.Slider.value, 25)
assert.equal(app.writes, 1)

// A failed read or write keeps the approval and recovers on a later poll.
app.offline = true
mock.timers.tick(2000)
await settle()
assert.equal(app.state.status, 'loading')
app.offline = false
mock.timers.tick(2000)
await settle()
assert.equal(app.state.tree.Slider.value, 25)

// Revocation stops an edit and ends access.
app.fixture.capabilities[1].enabled = false
app.state.send({ op: 'edit', model: 'room.target', value: 28 })
await settle()
assert.deepEqual(app.state, { status: 'failed' })
assert.equal(app.writes, 1)
assert.equal(app.freed, 1)

// Closing drops an edit and setup that are still in flight.
const closing = run()
await settle()
closing.state.allow()
await settle()
const last = closing.state
last.send({ op: 'edit', model: 'room.target', value: 28 })
closing.close()
await settle()
last.send({ op: 'edit', model: 'room.target', value: 29 })
mock.timers.tick(4000)
await settle()
assert.equal(closing.writes, 0)
assert.equal(closing.reads, 1)
const early = run()
early.close()
await settle()
assert.equal(early.state.status, 'loading')
assert.equal(early.freed, 1)

// A read-only service asks to read and shows its snapshot.
const status = run('status')
await settle()
assert.equal(status.state.writable, false)
assert.equal(status.reads, 0)
status.state.allow()
await settle()
assert.equal(status.state.tree.Column[1].Keyed.child.Text, 'Lab: 21')
status.close()

// A connection that never recovers ends access.
const lost = run()
await settle()
lost.state.allow()
await settle()
lost.offline = true
for (let i = 0; i < 16; i++) {
  mock.timers.tick(2000)
  await settle()
}
assert.equal(lost.state.status, 'loading')
mock.timers.tick(2000)
assert.deepEqual(lost.state, { status: 'failed' })
assert.equal(lost.freed, 1)

// An app that requires nothing opens without asking, and stays open.
const local = run('local')
await settle()
assert.equal(local.state.tree.Button.text, '0')
local.state.send({ op: 'click', id: 'add' })
mock.timers.tick(60_000)
await settle()
assert.equal(local.state.tree.Button.text, '1')
local.close()
assert.equal(local.freed, 1)
