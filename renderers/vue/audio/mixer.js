import { createApp, h, shallowRef } from 'vue'
import { parse } from 'yaml'
import { completeProperty, sendRuntime } from '../../../bindings/js/index.js'
import { RuntimeTree } from '../src/vue/RuntimeTree'
import yaml from './main.yaml?raw'
import description from './service.yaml?raw'

export function mountMixer(session) {
  const tree = shallowRef()
  const external = document.querySelector('#external')
  const reject = document.querySelector('#reject')
  const state = document.querySelector('#state')
  const snapshot = { volume: 35, muted: false }
  let revision = 1

  let disposed = false
  const routes = new Map([['audio.volume', async edit => {
    if (edit) {
      await new Promise(resolve => setTimeout(resolve, 600))
      if (disposed) return null
      if (reject.checked) {
        reject.checked = false
        return { rejected: true }
      }
      if (edit.base_revision !== revision) {
        return { epoch: 'demo', revision, value: snapshot.volume, conflict: true }
      }
      snapshot.volume = edit.value
      revision++
    }
    return { epoch: 'demo', revision, value: snapshot.volume }
  }]])

  function send(command) {
    const response = sendRuntime(session, command)
    tree.value = response.tree
    for (const call of response.calls) {
      if (call.alias !== 'audio' || call.method !== 'toggleMute') throw new Error('Unexpected call')
      snapshot.muted = !snapshot.muted
      send({ op: 'snapshot', alias: 'audio', values: snapshot })
      send({ op: 'finish_call', id: call.id, result: { Ok: null } })
    }
    for (const request of response.properties ?? []) {
      completeProperty(request, routes).then(command => {
        if (!disposed) send(command)
      })
    }
    external.value = snapshot.volume
    state.value = snapshot.volume + '%' + (snapshot.muted ? ' · muted' : '')
  }

  function observe() {
    send({ op: 'poll_property', model: 'audio.volume' })
  }

  external.oninput = () => {
    snapshot.volume = external.valueAsNumber
    revision++
    observe()
  }

  send({ op: 'load', yaml, grants: { audio: { service: parse(description), snapshot } } })
  observe()
  const app = createApp({ render: () => h(RuntimeTree, { tree: tree.value, onCommand: send }) })
  app.onUnmount(() => {
    disposed = true
    external.oninput = null
  })
  app.mount('#screen')
  return app
}
