import { serveSession } from './session-host';

declare const self: DedicatedWorkerGlobalScope;

serveSession(self);
