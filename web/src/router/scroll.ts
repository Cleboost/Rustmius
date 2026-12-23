/* Parts of the home page, each with its own address: /install rather than /#install. */
export const SECTIONS = ['features', 'multiplayer', 'security', 'install'] as const

export const sectionOf = (path: string) => SECTIONS.find((id) => path === `/${id}`)

/* scrollIntoView respects the scroll margin that clears the sticky header. */
export function scrollToPath(path: string, behavior: ScrollBehavior = 'auto') {
  const section = sectionOf(path)
  if (section) document.getElementById(section)?.scrollIntoView({ behavior })
  else window.scrollTo({ top: 0, behavior })
}
