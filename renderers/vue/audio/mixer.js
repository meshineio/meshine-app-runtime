import { createApp, h, shallowRef } from 'vue'
import { parse } from 'yaml'
import { sendRuntime } from '../../../bindings/js/index.js'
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

  function send(command) {
    const response = sendRuntime(session, command)
    tree.value = response.tree
    for (const call of response.calls) {
      if (call.alias !== 'audio' || call.method !== 'toggleMute') throw new Error('Unexpected call')
      snapshot.muted = !snapshot.muted
      send({ op: 'snapshot', alias: 'audio', values: snapshot })
    }
    for (const write of response.writes) {
      if (write.model !== 'audio.volume') throw new Error('Unexpected write')
      setTimeout(() => {
        let result
        if (reject.checked) {
          reject.checked = false
          result = { Err: 'The desktop rejected this change.' }
        } else if (write.base_revision !== revision) {
          result = { Err: 'Volume changed on the desktop. Try again.' }
        } else {
          snapshot.volume = write.value
          result = { Ok: [snapshot.volume, ++revision] }
        }
        send({ op: 'finish_write', id: write.id, result })
      }, 600)
    }
    external.value = snapshot.volume
    state.value = snapshot.volume + '%' + (snapshot.muted ? ' · muted' : '')
  }

  function observe() {
    send({ op: 'observe', model: 'audio.volume', value: snapshot.volume, revision })
  }

  external.oninput = () => {
    snapshot.volume = external.valueAsNumber
    revision++
    observe()
  }

  send({ op: 'load', yaml, grants: { audio: { service: parse(description), snapshot } } })
  observe()
  const app = createApp({ render: () => h(RuntimeTree, { tree: tree.value, onCommand: send }) })
  app.mount('#screen')
  return app
}
