import { createRoot } from 'react-dom/client';

import { Page } from './page.tsx';
import { ListeningPlayer } from './player.ts';
import type { ServedSession } from './session.ts';
import './style.css';

declare global {
  interface Window {
    /** For measuring in the console and in the browser tests. */
    listening?: ListeningPlayer;
  }
}

async function start(): Promise<void> {
  const element = document.getElementById('root');
  if (!element) throw new Error('#root is missing');
  if (!crossOriginIsolated) {
    throw new Error('This page needs the headers that `npm run listen` serves it with.');
  }
  const response = await fetch('/session.json');
  if (!response.ok) throw new Error(`the session could not be loaded: ${response.status}`);
  const session = (await response.json()) as ServedSession;
  document.title = session.title;
  const player = new ListeningPlayer(session.blocks);
  window.listening = player;
  createRoot(element).render(<Page session={session} player={player} />);
}

start().catch((error: unknown) => {
  console.error(error);
  document.body.textContent = String(error);
});
