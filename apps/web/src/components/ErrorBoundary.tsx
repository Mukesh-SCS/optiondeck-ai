import { Component, type ReactNode } from 'react'

interface Props {
  children: ReactNode
}

interface State {
  error: string | null
}

export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null }

  static getDerivedStateFromError(error: unknown): State {
    return {
      error: error instanceof Error ? error.message : String(error),
    }
  }

  render() {
    if (this.state.error) {
      return (
        <div className="flex h-full items-center justify-center p-6 text-center">
          <div>
            <h1 className="text-lg font-semibold text-[var(--red)]">UI crashed</h1>
            <p className="mt-2 max-w-lg text-sm text-[var(--muted)]">{this.state.error}</p>
            <button
              type="button"
              className="mt-4 rounded bg-[var(--accent)] px-3 py-1.5 text-xs text-white"
              onClick={() => this.setState({ error: null })}
            >
              Try again
            </button>
          </div>
        </div>
      )
    }
    return this.props.children
  }
}
