/* The interactive replica served from public/demo. */
export interface DemoState {
  mode: 'idle' | 'auto' | 'user'
  playing: boolean
}

export interface DemoPlayer {
  start(): void
  play(chapter?: number): void
  toggle(): void
  destroy(): void
}

declare global {
  interface Window {
    RustmiusDemo?: {
      mount(
        frame: HTMLElement,
        options: {
          wait?: boolean
          onChapter?: (index: number) => void
          onState?: (state: DemoState) => void
        },
      ): DemoPlayer
    }
  }
}
