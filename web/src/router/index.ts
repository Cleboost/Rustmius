import { nextTick } from 'vue'
import { createRouter, createWebHistory, START_LOCATION } from 'vue-router'
import HomeView from '../views/HomeView.vue'
import ShareView from '../views/ShareView.vue'
import { scrollToPath, sectionOf, SECTIONS } from './scroll'

const router = createRouter({
  history: createWebHistory(import.meta.env.BASE_URL),
  routes: [
    {
      /* A parameter, not aliases: the router treats two aliases as the same place. */
      path: `/:section(${SECTIONS.join('|')})?`,
      name: 'home',
      component: HomeView,
    },
    {
      path: '/benchmarks',
      name: 'benchmarks',
      component: () => import('../views/BenchmarksView.vue'),
    },
    {
      path: '/share',
      name: 'share',
      component: ShareView,
    },
    {
      path: '/:pathMatch(.*)*',
      redirect: '/',
    },
  ],
  async scrollBehavior(to, from, savedPosition) {
    /* The share page keeps its ticket in the hash: never treat it as a place to scroll to. */
    if (to.name === 'share') return { top: 0, behavior: 'instant' }
    if (savedPosition) return { ...savedPosition, behavior: 'instant' }
    await nextTick()
    /* Glide within the page, but jump when arriving from another one. */
    scrollToPath(to.path, from !== START_LOCATION && to.name === from.name ? 'auto' : 'instant')
    return false
  },
})

/* Links to the old /#install and /#features still work. */
router.beforeEach((to) => {
  if (to.path === '/' && sectionOf(`/${to.hash.slice(1)}`)) {
    return { path: `/${to.hash.slice(1)}`, query: to.query, replace: true }
  }
})

export default router
