// Keep the ID when a completion cannot cross the bounded JSON bridge.
export function sendRuntime(session, command) {
  const { op, id, alias, model } = command
  const fallback = op === 'snapshot' ? { op, alias, values: null }
    : op === 'observe' ? { op, model, value: null }
    : op === 'finish_call' ? { op, id, result: { Err: 'Result unavailable' } }
    : (op === 'finish_write' || op === 'finish_property') ? { op, id, result: null }
    : undefined
  let input
  try {
    input = JSON.stringify(command)
    if (fallback && new TextEncoder().encode(input).length > 1_048_576) {
      input = JSON.stringify(fallback)
    }
  } catch (error) {
    if (!fallback) throw error
    input = JSON.stringify(fallback)
  }
  let response = JSON.parse(session.send(input))
  // Retry only a parser rejection. Executed commands must never be replayed.
  if (response.invalid_command && fallback) {
    response = JSON.parse(session.send(JSON.stringify(fallback)))
  }
  if (response.error) throw new Error(response.error)
  return response
}

// Routes come from the host's grants, never the screen.
export async function completeProperty({ id, model, payload }, routes) {
  let result = null
  try {
    const invoke = routes.get(model)
    if (invoke) result = await invoke(payload)
  } catch {
    // An uncertain write must be refreshed, never retried.
  }
  return { op: 'finish_property', id, result }
}

export function propertyRoutes(response, invoke) {
  return new Map(Object.entries(response.routes).map(([model, { capability, route }]) =>
    [model, payload => invoke(capability, route, payload)]))
}

// Run one property app until it fails or the host closes it. Access lasts that long.
export function openPropertyApp({ id, open, host, onState }) {
  let session
  let access
  let timer
  let active = true

  function close() {
    active = false
    clearInterval(timer)
    session?.free()
    session = undefined
  }
  function fail() {
    if (!active) return
    close()
    onState({ status: 'failed' })
  }
  async function check() {
    const capabilities = await host.capabilities()
    if (!active) throw new Error('Closed')
    return sendRuntime(session, { op: 'request_access', id, capabilities }).access
  }
  async function call(procedure, payload) {
    await check()
    if (!active) throw new Error('Closed')
    return host.invoke(access.key_exchange, procedure, payload)
  }
  function start(bundle, providers) {
    const routes = propertyRoutes(sendRuntime(session, { op: 'load_bundle', id, bundle, providers }),
      (_, route, payload) => call(route, payload))
    function send(command) {
      if (!active) return
      try {
        const response = sendRuntime(session, command)
        onState(response.properties_ready
          ? { status: 'ready', tree: response.tree, send } : { status: 'loading' })
        for (const request of response.properties ?? []) {
          completeProperty(request, routes).then(reply => reply.result == null ? fail() : send(reply))
        }
      } catch {
        fail()
      }
    }
    function poll() {
      for (const model of routes.keys()) send({ op: 'poll_property', model })
    }
    timer = setInterval(poll, 2000)
    poll()
  }
  async function allow() {
    if (!active) return
    onState({ status: 'loading' })
    try {
      const providers = await call(access.describe, null)
      if (!active) return
      const bundle = await host.manifest()
      if (active) start(bundle, providers)
    } catch {
      fail()
    }
  }
  async function prepare() {
    onState({ status: 'loading' })
    try {
      const opened = await open()
      if (!active) return opened.free()
      session = opened
      access = await check()
      if (active) onState({ status: 'consent', capability: access.capability, allow })
    } catch {
      fail()
    }
  }
  prepare()
  return close
}
