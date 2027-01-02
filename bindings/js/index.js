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
  let access = []
  let optional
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
    try {
      return sendRuntime(session, { op: 'request_access', id, capabilities, optional }).access
    } catch (error) {
      fail()
      throw error
    }
  }
  async function call(capability, procedure, payload) {
    await check()
    if (!active) throw new Error('Closed')
    const provider = access.find(a => a.capability === capability)
    return host.invoke(provider.key_exchange, procedure, payload)
  }
  async function prepare() {
    onState({ status: 'loading' })
    try {
      const opened = await open()
      if (!active) return opened.free()
      session = opened
      const bundle = await host.manifest()
      if (!active) return
      if (bundle && !bundle.uses) {
        close()
        return onState({ status: 'outdated' })
      }
      optional = bundle?.optional
      access = await check()
      // Capabilities of one provider share its catalog. Required ones come first.
      const catalogs = new Map([...access].reverse().map(a => [a.describe, a]))
      const providers = Object.fromEntries(await Promise.all([...catalogs].map(
        async ([describe, { capability, optional }]) => {
          try {
            return [describe, await call(capability, describe, null)]
          } catch (error) {
            if (!optional) throw error
            return [describe, []]
          }
        })))
      if (!active) return
      const loaded = sendRuntime(session, { op: 'load_bundle', id, bundle, providers })
      const routes = propertyRoutes(loaded, call)
      const methods = propertyRoutes({ routes: loaded.methods }, call)
      if (!loaded.permission) return start(routes, methods)
      // Nothing is read or run until the user approves.
      onState({ status: 'consent', permission: loaded.permission, allow: () => start(routes, methods) })
    } catch {
      fail()
    }
  }
  function start(routes, methods) {
    if (!active || timer) return
    let waiting = 0
    function send(command) {
      if (!active) return
      try {
        const response = sendRuntime(session, command)
        if (response.properties_ready) waiting = 0
        onState(response.properties_ready
          ? { status: 'ready', tree: response.tree, send } : { status: 'loading' })
        for (const request of response.properties ?? []) {
          completeProperty(request, routes).then(send)
        }
        response.calls.forEach(act)
      } catch {
        fail()
      }
    }
    function refresh() {
      for (const model of routes.keys()) send({ op: 'poll_property', model })
    }
    // Runs an action once. Its effect can show in any value.
    async function act({ id, alias, method, args }) {
      let result
      try {
        result = { Ok: await methods.get(`${alias}.${method}`)(args) ?? null }
      } catch {
        result = { Err: 'The action failed or timed out.' }
      }
      send({ op: 'finish_call', id, result })
      refresh()
    }
    function poll() {
      // Short failures recover. After about 30 seconds without a full reading, let the user retry.
      if (waiting++ === 15) return fail()
      // Without values to read, only confirm that access still holds.
      if (!routes.size) return void check().then(() => { waiting = 0 }, () => {})
      refresh()
    }
    if (access.length) timer = setInterval(poll, 2000)
    if (routes.size) poll()
    else send({ op: 'render' })
  }
  prepare()
  return close
}
