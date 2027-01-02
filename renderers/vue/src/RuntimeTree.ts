import { defineComponent, h, ref, type PropType, type VNode } from 'vue'
import { manifestIcons } from './icons'

export type RuntimeValue = number | string | boolean

export type RuntimeNode =
  | { Column: RuntimeNode[] }
  | { Row: RuntimeNode[] }
  | { Card: RuntimeNode[] }
  | { Grid: { columns: number; square?: boolean; children: RuntimeNode[]; spans?: number[] } }
  | { Component: { id: string; child: RuntimeNode } }
  | { Keyed: { key: string; child: RuntimeNode } }
  | { Text: string }
  | { Icon: string }
  | { Image: { src: string; alt: string } }
  | { Button: RuntimeButtonNode }
  | { Switch: { id: number; model: string; label: string; value: boolean; status?: RuntimeStatus } }
  | { Select: {
      id: number; model: string; label: string; selected: number | null
      options: { label: string; value: RuntimeValue }[]; status?: RuntimeStatus
    } }
  | { Progress: { value: number } }
  | { Slider: {
      id: number; model: string; label?: string; min: number; max: number; step?: number; value: number
      status: 'Ready' | RuntimeStatus
    } }

type RuntimeStatus = 'Stale' | 'Pending' | { Error: string }

type RuntimeButtonNode = {
  id: string; text: string; icon?: string; confirm?: string; disabled: boolean
  status?: 'Pending' | { Error: string }
}

export type RuntimeInput =
  | { op: 'click'; id: string }
  | { op: 'edit'; model: string; value: RuntimeValue }

// Controls use Bootstrap's classes, so they follow the host's theme.
const stack = { display: 'flex', flexDirection: 'column', gap: '12px', textAlign: 'start' } as const
// Plain children are centered by the text alignment, and controls take the full width.
const card = { display: 'flex', flexDirection: 'column', justifyContent: 'center', gap: '12px', width: '100%', padding: '12px', textAlign: 'center' } as const
const inline = { display: 'flex', flexWrap: 'wrap', alignItems: 'center', gap: '12px' } as const
// Icons in cards and tiles.
const tileIconSize = 32
const press = { padding: '6px 16px', borderRadius: '8px' }
// A button that looks like a card, which a plain one stops doing under the pointer.
const tileButton = {
  flexGrow: 1, flexDirection: 'column',
  '--bs-btn-hover-bg': 'var(--bs-tertiary-bg)', '--bs-btn-hover-border-color': 'var(--bs-border-color)',
  '--bs-btn-active-bg': 'var(--bs-secondary-bg)', '--bs-btn-active-border-color': 'var(--bs-border-color)',
  '--bs-btn-disabled-border-color': 'var(--bs-border-color)', '--bs-btn-focus-shadow-rgb': 'var(--bs-primary-rgb)',
} as const

function drawError(status?: 'Ready' | RuntimeStatus): VNode | null {
  return typeof status === 'object' ? h('div', { role: 'alert', class: 'text-danger small' }, status.Error) : null
}

function drawIcon(name: string, size = 24): VNode | null {
  const paths = manifestIcons[name]
  return paths
    ? h('svg', { viewBox: '0 0 24 24', width: size, height: size, fill: 'currentColor', 'aria-hidden': true },
        paths.map(d => h('path', { d })))
    : null
}

// Sends the click, after asking when the button has a question.
const RuntimeButton = defineComponent({
  // Fill the width of a grid cell, or all of a square one with the icon on top.
  props: { button: { type: Object as PropType<RuntimeButtonNode>, required: true }, fill: Boolean, tile: Boolean },
  emits: { activate: () => true },
  setup(props, { emit }) {
    const asking = ref(false)
    return () => {
      const { text, icon, confirm, status } = props.button
      const disabled = props.button.disabled || status === 'Pending'
      if (asking.value && confirm !== undefined) {
        return h('div', {
          role: 'alertdialog', 'aria-label': confirm,
          class: props.tile ? 'card' : undefined, style: props.tile ? { ...card, height: '100%' } : inline,
        }, [
          h('span', confirm),
          h('button', { type: 'button', class: 'btn btn-outline-secondary', style: press, onClick: () => { asking.value = false } }, 'Cancel'),
          h('button', {
            type: 'button', class: 'btn btn-primary', style: press, disabled, onClick: () => { asking.value = false; emit('activate') },
          }, text),
        ])
      }
      const button = h('button', {
        type: 'button', class: props.tile ? 'btn card' : 'btn btn-primary', disabled, 'aria-busy': status === 'Pending',
        style: { ...(props.tile ? tileButton : press), width: props.fill ? '100%' : undefined, display: 'inline-flex', alignItems: 'center', justifyContent: 'center', gap: '6px' },
        onClick: () => { if (confirm === undefined) emit('activate'); else asking.value = true },
      }, icon === undefined ? text : [drawIcon(icon, props.tile ? tileIconSize : undefined), text])
      const tile = { display: 'flex', flexDirection: 'column', height: '100%' } as const
      return h('div', { style: props.tile ? tile : undefined }, [
        button, drawError(status),
      ])
    }
  },
})

export const RuntimeTree = defineComponent({
  name: 'RuntimeTree',
  props: {
    tree: { type: Object as PropType<RuntimeNode>, required: true },
  },
  emits: { command: (_command: RuntimeInput) => true },
  setup(props, { emit }) {
    function draw(node: RuntimeNode, fill = false, tile = false, iconSize = 24): VNode {
      if ('Column' in node) {
        return h('div', { style: stack }, node.Column.map(child => draw(child)))
      }
      if ('Row' in node) return h('div', { style: inline }, node.Row.map(child => draw(child)))
      if ('Card' in node) {
        return h('div', { class: 'card', style: { ...card, height: fill ? '100%' : undefined } }, node.Card.map(child => draw(child, false, false, tileIconSize)))
      }
      if ('Grid' in node) {
        const { columns, square, children, spans } = node.Grid
        const gridTemplateColumns = `repeat(${columns}, minmax(0, 1fr))`
        // Keep square cells from growing with a wide page.
        const maxWidth = square ? `${columns * 200}px` : undefined
        return h('div', { style: { display: 'grid', gridTemplateColumns, gap: '12px', width: '100%', maxWidth, marginInline: 'auto', textAlign: 'start' } }, children.map((child, i) => {
          const span = spans?.[i] ?? 1
          const tile = square && span === 1
          const content = draw(child, true, tile)
          // The aspect ratio is a minimum, so long content still fits.
          return h('div', {
            key: content.key ?? undefined,
            style: { gridColumn: span > 1 ? `span ${span}` : undefined, minWidth: 0, aspectRatio: tile ? '1' : undefined },
          }, [content])
        }))
      }
      if ('Component' in node) {
        return h('div', { key: 'component:' + node.Component.id, style: fill ? { height: '100%' } : undefined }, [draw(node.Component.child, fill, tile)])
      }
      if ('Keyed' in node) {
        return h('div', { key: 'row:' + node.Keyed.key, style: fill ? { height: '100%' } : undefined }, [draw(node.Keyed.child, fill, tile)])
      }
      if ('Text' in node) return h('span', node.Text)
      if ('Button' in node) {
        const { id } = node.Button
        return h(RuntimeButton, {
          key: 'button:' + id, button: node.Button, fill, tile, onActivate: () => emit('command', { op: 'click', id }),
        })
      }
      if ('Icon' in node) return h('span', { style: { lineHeight: 0 } }, [drawIcon(node.Icon, iconSize)])
      if ('Image' in node) {
        const { src, alt } = node.Image
        return src ? h('div', { style: { lineHeight: 0 } }, [h('img', { src, alt, style: { maxWidth: '100%' } })]) : h('span', alt)
      }
      if ('Switch' in node) {
        const { id, model, label, value, status } = node.Switch
        return h('div', { key: 'switch:' + id }, [h('label', { class: 'form-check form-switch m-0' }, [
          h('input', {
            type: 'checkbox', role: 'switch', class: 'form-check-input', checked: value,
            disabled: status === 'Stale', 'aria-busy': status === 'Pending',
            onChange: (event: Event) => emit('command', {
              op: 'edit', model, value: (event.target as HTMLInputElement).checked,
            }),
          }),
          label,
        ]), drawError(status)])
      }
      if ('Select' in node) {
        const { id, model, label, options, selected, status } = node.Select
        return h('div', { key: 'select:' + id, style: { width: '100%', maxWidth: '320px' } }, [h('label', { style: { ...stack, gap: '4px' } }, [
          label,
          h('select', {
            class: 'form-select', disabled: status === 'Stale', 'aria-busy': status === 'Pending',
            onChange: (event: Event) => {
              const option = options[Number((event.target as HTMLSelectElement).value)]
              if (option) emit('command', { op: 'edit', model, value: option.value })
            },
          }, [
            selected === null ? h('option', { key: 'none', value: '', selected: true, disabled: true }) : null,
            ...options.map((option, i) => h('option', { key: i, value: i, selected: i === selected }, option.label)),
          ]),
        ]), drawError(status)])
      }
      if ('Progress' in node) return h('progress', { max: 100, value: node.Progress.value, style: { width: '100%', accentColor: 'var(--bs-blue)' } })
      const { model, label, min, max, step, value, status } = node.Slider
      return h('div', { key: 'slider:' + node.Slider.id }, [
        label === undefined ? null : h('div', label),
        h('input', {
          type: 'range', class: 'form-range', 'aria-label': label ?? model, min, max, step: step ?? 1,
          style: { width: '100%' },
          value: Math.min(max, Math.max(min, value)), 'aria-valuetext': String(value),
          disabled: status === 'Stale', 'aria-busy': status === 'Pending',
          onInput: (event: Event) => emit('command', {
            op: 'edit', model, value: (event.target as HTMLInputElement).valueAsNumber,
          }),
        }),
        drawError(status),
      ])
    }
    return () => draw(props.tree)
  },
})
