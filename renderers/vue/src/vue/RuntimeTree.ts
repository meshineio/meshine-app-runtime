import { defineComponent, h, type PropType, type VNode } from 'vue'

export type RuntimeNode =
  | { Column: RuntimeNode[] }
  | { Component: { id: string; child: RuntimeNode } }
  | { Keyed: { key: string; child: RuntimeNode } }
  | { Text: string }
  | { Button: { id: string; text: string; disabled: boolean } }
  | { Progress: { value: number } }
  | { Slider: {
      id: number; model: string; min: number; max: number; value: number
      status: 'Ready' | 'Stale' | 'Pending' | { Error: string }
    } }

export type RuntimeInput =
  | { op: 'click'; id: string }
  | { op: 'edit'; model: string; value: number }

export const RuntimeTree = defineComponent({
  name: 'RuntimeTree',
  props: {
    tree: { type: Object as PropType<RuntimeNode>, required: true },
  },
  emits: { command: (_command: RuntimeInput) => true },
  setup(props, { emit }) {
    function draw(node: RuntimeNode): VNode {
      if ('Column' in node) {
        return h('div', { style: { display: 'flex', flexDirection: 'column' } }, node.Column.map(draw))
      }
      if ('Component' in node) {
        return h('div', { key: 'component:' + node.Component.id }, [draw(node.Component.child)])
      }
      if ('Keyed' in node) {
        return h('div', { key: 'row:' + node.Keyed.key }, [draw(node.Keyed.child)])
      }
      if ('Text' in node) return h('span', node.Text)
      if ('Button' in node) {
        const { id, disabled, text } = node.Button
        return h('button', {
          key: 'button:' + id, type: 'button', disabled,
          onClick: () => emit('command', { op: 'click', id }),
        }, text)
      }
      if ('Progress' in node) return h('progress', { max: 100, value: node.Progress.value })
      const { model, min, max, value, status } = node.Slider
      return h('div', { key: 'slider:' + node.Slider.id }, [
        h('input', {
          type: 'range', 'aria-label': model, min, max,
          value: Math.min(max, Math.max(min, value)), 'aria-valuetext': String(value),
          disabled: status === 'Stale', 'aria-busy': status === 'Pending',
          onInput: (event: Event) => emit('command', {
            op: 'edit', model, value: (event.target as HTMLInputElement).valueAsNumber,
          }),
        }),
        typeof status === 'object' ? h('span', { role: 'alert' }, status.Error) : null,
      ])
    }
    return () => draw(props.tree)
  },
})
