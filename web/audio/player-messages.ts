/** What the session's Worker sends to the player: a chunk to play after the others, or chunks to
 * play instead of all that it has not played yet. */
export type PlayerMessage = Float32Array<ArrayBuffer> | Float32Array<ArrayBuffer>[];

/**
 * What the player sends back: a chunk once it is played, or word that it has replaced what it had
 * not played yet. The next chunk to come back then does not go on from the last one.
 */
export type PlayedMessage = Float32Array<ArrayBuffer> | 'replaced';
