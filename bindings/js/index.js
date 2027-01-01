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
