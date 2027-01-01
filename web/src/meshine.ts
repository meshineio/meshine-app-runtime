// Only pass a trusted session and grants approved for this app on this device.
export async function loadMeshineApp(
  host: { call(procedure: string, args: string[]): Promise<{ args?: unknown[] }> },
  session: { send(input: string): string },
  id: string,
  grants: Record<string, unknown>,
) {
  const result = await host.call('com.deskconn.manifest.get', [id])
  const bundle = result.args?.[0]
  if (!bundle) throw new Error('Missing Meshine manifest')
  return sendRuntime(session, { op: 'load_bundle', id, bundle, grants })
}

// Keep the ID when a completion cannot cross the bounded JSON bridge.
export function sendRuntime(
  session: { send(input: string): string },
  command: { op: string; id?: unknown; [key: string]: unknown },
) {
  const { op, id, alias, model } = command
  const fallback = op === 'snapshot' ? { op, alias, values: null }
    : op === 'observe' ? { op, model, value: null }
    : op === 'finish_call' ? { op, id, result: { Err: 'Result unavailable' } }
    : op === 'finish_write' ? { op, id, result: null }
    : undefined
  let input: string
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
