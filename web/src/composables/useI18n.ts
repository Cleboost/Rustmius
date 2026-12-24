import { computed, readonly, ref } from 'vue'
import de from '../i18n/de.json'
import en from '../i18n/en.json'
import es from '../i18n/es.json'
import fr from '../i18n/fr.json'

export const LOCALES = [
  { id: 'en', code: 'EN', name: 'English' },
  { id: 'fr', code: 'FR', name: 'Français' },
  { id: 'de', code: 'DE', name: 'Deutsch' },
  { id: 'es', code: 'ES', name: 'Español' },
] as const

export type Locale = (typeof LOCALES)[number]['id']
/* Typed on English, so a key missing from another file fails the build. */
type Messages = typeof en

const STORAGE_KEY = 'rustmius-lang'
const messages: Record<Locale, Messages> = { en, fr, de, es }

const isLocale = (value: string | null | undefined): value is Locale =>
  LOCALES.some((locale) => locale.id === value)

function detectLocale(): Locale {
  const query = new URLSearchParams(window.location.search).get('lang')
  if (isLocale(query)) return query
  try {
    const stored = localStorage.getItem(STORAGE_KEY)
    if (isLocale(stored)) return stored
  } catch {
    /* Storage can be blocked: fall through to the browser language. */
  }
  const browser = (navigator.language || 'en').slice(0, 2).toLowerCase()
  return isLocale(browser) ? browser : 'en'
}

const locale = ref<Locale>(detectLocale())
document.documentElement.lang = locale.value

function lookup(source: unknown, key: string): string | undefined {
  let value: unknown = source
  for (const part of key.split('.')) {
    if (typeof value !== 'object' || value === null) return undefined
    value = (value as Record<string, unknown>)[part]
  }
  return typeof value === 'string' ? value : undefined
}

function t(key: string, params?: Record<string, string | number>): string {
  const value = lookup(messages[locale.value], key) ?? lookup(en, key) ?? key
  if (!params) return value
  return value.replace(/\{(\w+)\}/g, (_, k: string) =>
    k in params ? String(params[k]) : `{${k}}`,
  )
}

function n(value: number, decimals = 0): string {
  return new Intl.NumberFormat(locale.value, {
    minimumFractionDigits: decimals,
    maximumFractionDigits: decimals,
  }).format(value)
}

function setLocale(next: Locale) {
  locale.value = next
  document.documentElement.lang = next
  try {
    localStorage.setItem(STORAGE_KEY, next)
  } catch {
    /* The choice then lasts for this visit only. */
  }
  const url = new URL(window.location.href)
  if (next === 'en') url.searchParams.delete('lang')
  else url.searchParams.set('lang', next)
  /* Keep the router's own history state. */
  window.history.replaceState(window.history.state, '', url)
}

export function useI18n() {
  return {
    locale: readonly(locale),
    code: computed(() => LOCALES.find((item) => item.id === locale.value)!.code),
    t,
    n,
    setLocale,
  }
}
