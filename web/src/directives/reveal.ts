import type { Directive } from 'vue'

type Side = 'up' | 'left' | 'right'

let observer: IntersectionObserver | undefined

const getObserver = () =>
  (observer ??= new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue
        entry.target.classList.add('reveal-in')
        observer?.unobserve(entry.target)
      }
    },
    { rootMargin: '0px 0px -8% 0px', threshold: 0.12 },
  ))

/* Raises a block into place the first time it enters the screen. */
export const vReveal: Directive<HTMLElement, Side> = {
  mounted(el, { value }) {
    el.dataset.reveal = value
    if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) return
    const rect = el.getBoundingClientRect()
    if (rect.top < window.innerHeight * 0.92 && rect.bottom > 0) return
    el.classList.add('reveal-pending')
    getObserver().observe(el)
  },
  unmounted(el) {
    observer?.unobserve(el)
  },
}
