/** What the development page sends to its Worker, besides the session's own messages. */
export interface LoadRequest {
  type: 'load';
  on: boolean;
}

/** What the development page's Worker adds to the session's own messages. */
export interface LoadProgress {
  type: 'loadProgress';
  /** Sound rendered in the background since the start, in seconds. */
  seconds: number;
}

/** What the Worker that saves a timeline reports. */
export interface PrepareProgress {
  /** Minutes played and handed over for saving. */
  minutes: number;
  /** Whether everything is saved. */
  done: boolean;
}
