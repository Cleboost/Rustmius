import { readonly, ref } from 'vue'

export type Theme = 'dark' | 'light'

const STORAGE_KEY = 'rustmius-theme'

/* index.html sets the attribute before the first paint, to avoid a flash. */
const theme = ref<Theme>(
  document.documentElement.dataset.theme === 'light' ? 'light' : 'dark',
)

function apply(next: Theme) {
  theme.value = next
  document.documentElement.dataset.theme = next
  document.documentElement.style.colorScheme = next
  document
    .querySelector('meta[name="theme-color"]')
    ?.setAttribute('content', next === 'light' ? '#F6F7F8' : '#0E1217')
}

apply(theme.value)

function toggleTheme() {
  apply(theme.value === 'light' ? 'dark' : 'light')
  try {
    localStorage.setItem(STORAGE_KEY, theme.value)
  } catch {
    /* The choice then lasts for this visit only. */
  }
}

export function useTheme() {
  return { theme: readonly(theme), toggleTheme }
}
