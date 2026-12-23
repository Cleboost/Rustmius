import { watchEffect } from 'vue'
import { useRoute } from 'vue-router'
import { useI18n } from './useI18n'

const setMeta = (selector: string, content: string) =>
  document.querySelector(selector)?.setAttribute('content', content)

/* Title and description follow the page and the language. */
export function usePageMeta() {
  const route = useRoute()
  const { t } = useI18n()

  watchEffect(() => {
    const page = String(route.name ?? 'home')
    const title = t(`meta.${page}.title`)
    const description = t(`meta.${page}.description`)
    document.title = title
    setMeta('meta[name="description"]', description)
    setMeta('meta[property="og:title"]', title)
    setMeta('meta[property="og:description"]', description)
  })
}
