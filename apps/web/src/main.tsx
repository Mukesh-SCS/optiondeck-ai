import { createRoot } from 'react-dom/client'
import './index.css'
import App from './App.tsx'
import { captureTokenFromUrl, ensureSessionToken } from './lib/session'
import { loadWorkspaceAsync } from './utils/workspaceStorage'
import { useMarketStore } from './store/marketStore'

captureTokenFromUrl()

async function boot() {
  await ensureSessionToken()
  const prefs = await loadWorkspaceAsync()
  useMarketStore.getState().hydrateWorkspace(prefs)
  createRoot(document.getElementById('root')!).render(<App />)
}

void boot()
