export function sendRuntime(
  session: { send(input: string): string },
  command: { op: string; id?: unknown; [key: string]: unknown },
): any
