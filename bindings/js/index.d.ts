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

export type PropertyAppState =
  | { status: 'loading' | 'failed' | 'outdated' }
  /** Ask the user to allow the permission, such as "read and change lights". */
  | { status: 'consent'; permission: string; allow: () => void }
  | { status: 'ready'; tree: any; send: (command: { op: string; [key: string]: unknown }) => void }

/** Supplies authenticated calls to one device. Each must enforce a timeout. */
export type PropertyHost = {
  capabilities(): Promise<unknown>
  manifest(): Promise<unknown>
  /** Call a procedure encrypted with the keys from keyExchange. A null payload is empty. */
  invoke(keyExchange: string, procedure: string, payload: unknown): Promise<unknown>
}

/** Returns a function that ends access and frees the session. */
export function openPropertyApp(options: {
  id: string
  open: () => Promise<{ send(input: string): string; free(): void }>
  host: PropertyHost
  onState: (state: PropertyAppState) => void
}): () => void
