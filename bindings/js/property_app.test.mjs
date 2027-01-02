import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { mock } from 'node:test'
import { openPropertyApp } from './index.js'
import { initSync, Session } from './dist/meshine_runtime.js'

const read = path => readFileSync(new URL(path, import.meta.url))
initSync({ module: read('./dist/meshine_runtime_bg.wasm') })
mock.timers.enable({ apis: ['setInterval'] })
const settle = () => new Promise(resolve => setImmediate(resolve))

function run(name = 'app', change = () => {}) {
  const fixture = JSON.parse(read(`../../integration/properties/${name}.json`))
  change(fixture)
  const test = { fixture, state: undefined, reads: 0, writes: 0, freed: 0, sample: fixture.sample ?? { epoch: 'a', revision: 1, value: 20 } }
  test.close = openPropertyApp({
    id: fixture.id,
    async open() {
      const session = new Session()
      return { send: input => session.send(input), free() { test.freed++; session.free() } }
    },
    host: {
      async capabilities() {
        if (test.down) throw new Error('Timed out')
        return fixture.capabilities
      },
      manifest: async () => fixture.manifest,
      async invoke(keyExchange, procedure, payload) {
        if (test.offline) throw new Error('Timed out')
        assert.equal(keyExchange, 'org.example.climate.key.exchange')
        if (procedure === 'org.example.climate.runtime.describe') return fixture.catalog
        if (procedure.endsWith('.method')) {
          test.calls = [...test.calls ?? [], [procedure, payload]]
          if (test.refuse) throw new Error('Refused')
          test.sample = { open: !test.sample?.open }
          return undefined
        }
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
assert.equal(app.state.permission, 'read and change climate')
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
assert.equal(status.state.permission, 'read climate')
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

// An action runs once, shows a failure on its button and refreshes values at once.
const vent = run('vent')
await settle()
assert.equal(vent.state.permission, 'read climate and run its actions')
assert.equal(vent.calls, undefined)
vent.state.allow()
await settle()
assert.equal(vent.state.tree.Column[0].Button.text, 'Open')
vent.state.send({ op: 'click', id: 'open' })
assert.equal(vent.state.tree.Column[0].Button.status, 'Pending')
await settle()
assert.deepEqual(vent.calls, [['org.example.climate.vent.open.method', [50]]])
assert.equal(vent.state.tree.Column[0].Button.text, 'Close')
vent.refuse = true
vent.state.send({ op: 'click', id: 'close' })
await settle()
assert.equal(vent.calls.length, 2)
assert.equal(vent.state.tree.Column[0].Button.status.Error, 'The action failed or timed out.')
mock.timers.tick(4000)
await settle()
assert.equal(vent.calls.length, 2)
// Revocation stops the next action.
vent.fixture.capabilities[1].enabled = false
vent.state.send({ op: 'click', id: 'close' })
await settle()
assert.deepEqual(vent.state, { status: 'failed' })
assert.equal(vent.calls.length, 2)

// An app with only actions ends when its access is revoked.
const actions = fixture => {
  delete fixture.sample
  delete fixture.catalog[0].snapshot
  delete fixture.catalog[0].service.properties
  fixture.manifest.screens.main.body = { type: 'button', id: 'open', text: 'Open', on: { click: 'vent.open(50)' } }
}
const only = run('vent', actions)
await settle()
assert.equal(only.state.permission, 'run climate actions')
only.state.allow()
await settle()
assert.equal(only.state.tree.Button.text, 'Open')
only.fixture.capabilities[1].enabled = false
mock.timers.tick(2000)
await settle()
assert.deepEqual(only.state, { status: 'failed' })

// Losing the connection ends it too, but a short failure doesn't.
const unreachable = run('vent', actions)
await settle()
unreachable.state.allow()
await settle()
for (const [down, polls] of [[true, 10], [false, 1], [true, 15]]) {
  unreachable.down = down
  for (let i = 0; i < polls; i++) {
    mock.timers.tick(2000)
    await settle()
  }
  assert.equal(unreachable.state.status, 'ready')
}
mock.timers.tick(2000)
assert.deepEqual(unreachable.state, { status: 'failed' })

// Each capability uses its own provider. An optional one can be missing.
for (const [lamps, broken] of [[true, false], [false, false], [true, true]]) {
  const fixture = JSON.parse(read('../../integration/properties/several.json'))
  fixture.capabilities[3].enabled = lamps
  const invoked = []
  let state
  const close = openPropertyApp({
    id: fixture.id,
    open: async () => new Session(),
    host: {
      capabilities: async () => fixture.capabilities,
      manifest: async () => fixture.manifest,
      async invoke(keyExchange, procedure, payload) {
        assert(procedure.startsWith(keyExchange.replace('key.exchange', '')))
        invoked.push(procedure)
        if (broken && keyExchange.includes('lamps')) throw new Error('Timed out')
        return fixture.providers[procedure] ?? { epoch: 'a', revision: 1, value: 10 }
      },
    },
    onState(next) { state = next },
  })
  await settle()
  const catalogs = lamps ? Object.keys(fixture.providers) : ['org.example.climate.runtime.describe']
  assert.deepEqual(invoked.splice(0).sort(), catalogs)
  state.allow()
  await settle()
  assert.equal(state.tree.Column[2].Row.length, lamps && !broken ? 4 : 1)
  assert.equal(invoked.splice(0).length, lamps && !broken ? 2 : 1)
  state.send({ op: 'click', id: 'open' })
  await settle()
  assert.equal(invoked[0], 'org.example.climate.vent.open.method')
  close()
}

// A required provider that can't answer still fails.
const silent = run()
silent.offline = true
await settle()
assert.deepEqual(silent.state, { status: 'failed' })

// An app in the format this runtime replaced.
const old = run('app', fixture => { delete fixture.manifest.uses })
await settle()
assert.deepEqual(old.state, { status: 'outdated' })
assert.equal(old.freed, 1)
