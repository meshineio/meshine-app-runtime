import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
import { initSync, Session } from '../bindings/js/dist/meshine_runtime.js'
import { openPropertyApp } from '../bindings/js/index.js'

initSync({ module: readFileSync('bindings/js/dist/meshine_runtime_bg.wasm') })
const lines = createInterface({ input: process.stdin })
const replies = lines[Symbol.asyncIterator]()
const print = message => process.stdout.write(JSON.stringify(message) + '\n')
async function call(keyExchange, procedure, payload) {
  print({ keyExchange, procedure, payload })
  const { error, result } = JSON.parse((await replies.next()).value)
  if (error) throw new Error(error)
  return result
}

let shown = false
openPropertyApp({
  id: 'processes',
  open: async () => new Session(),
  host: {
    capabilities: () => call('com.deskconn.key.exchange', 'com.deskconn.capabilities.list', null),
    manifest: () => call('', 'com.deskconn.manifest.get', 'processes'),
    invoke: call,
  },
  onState(state) {
    if (state.status === 'consent') {
      assert.equal(state.writable, false)
      state.allow()
    } else if (state.status === 'ready' && !shown) {
      assert.ok(state.tree.Column[0].Text.startsWith('Processes: '))
      assert.ok(state.tree.Column[1].Keyed.child.Column[1].Text.endsWith(' MiB'))
      shown = true
      print({ shown })
    } else if (state.status === 'failed') {
      assert.ok(shown, 'failed before showing processes')
      lines.close()
    }
  },
})
