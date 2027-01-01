export function sendRuntime(
  session: { send(input: string): string },
  command: { op: string; id?: unknown; [key: string]: unknown },
): any

export type PropertyEdit = { epoch: string; base_revision: number; value: number }
export function completeProperty(
  request: { id: number; model: string; payload: PropertyEdit | null },
  routes: ReadonlyMap<string, (payload: PropertyEdit | null) => Promise<unknown>>,
): Promise<{ op: 'finish_property'; id: number; result: unknown }>

export function propertyRoutes(
  response: { routes: Record<string, { capability: string; route: string }> },
  invoke: (capability: string, route: string, payload: PropertyEdit | null) => Promise<unknown>,
): Map<string, (payload: PropertyEdit | null) => Promise<unknown>>
