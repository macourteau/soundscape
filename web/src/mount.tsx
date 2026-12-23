import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './components/App';
import { followMediaKeys } from './media-keys';
import { createPage, type Page } from './page';
import type { StartSound } from './session/sound';
import './style.css';

/** Puts the page into the document, with something to listen to. */
export function mount(start: StartSound): Page {
  const root = document.getElementById('root');
  if (!root) throw new Error('there is no place for the page');
  const page = createPage(start);
  followMediaKeys(page);
  createRoot(root).render(
    <StrictMode>
      <App page={page} />
    </StrictMode>,
  );
  return page;
}
