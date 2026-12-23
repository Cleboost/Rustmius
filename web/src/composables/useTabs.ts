import { nextTick, type Ref } from 'vue'

/* Arrow keys, Home and End for a role="tablist". Buttons need id="<prefix>-<id>". */
export function useTabs<T extends string>(
  ids: readonly T[],
  selected: Ref<T>,
  prefix: string,
  orientation: 'horizontal' | 'vertical',
) {
  const [previous, next] =
    orientation === 'vertical' ? ['ArrowUp', 'ArrowDown'] : ['ArrowLeft', 'ArrowRight']

  async function onKeydown(event: KeyboardEvent) {
    const index = ids.indexOf(selected.value)
    let target: T | undefined
    if (event.key === previous) target = ids[(index - 1 + ids.length) % ids.length]
    else if (event.key === next) target = ids[(index + 1) % ids.length]
    else if (event.key === 'Home') target = ids[0]
    else if (event.key === 'End') target = ids[ids.length - 1]
    if (!target) return
    event.preventDefault()
    selected.value = target
    await nextTick()
    document.getElementById(`${prefix}-${target}`)?.focus()
  }

  return { onKeydown }
}
