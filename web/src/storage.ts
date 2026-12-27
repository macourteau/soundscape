/** Reads a value that this page has stored, unless the browser refuses or it is unusable. */
export function readStored<T>(
  name: string,
  isValid: (value: unknown) => value is T,
): T | undefined {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(key(name)) ?? 'null');
    if (isValid(value)) return value;
  } catch (error) {
    console.warn('Cannot read the stored', name, error);
  }
  return undefined;
}

/** Stores a value as JSON. Returns whether the browser kept it. */
export function store(name: string, value: unknown): boolean {
  try {
    localStorage.setItem(key(name), JSON.stringify(value));
    return true;
  } catch (error) {
    console.warn('Cannot store the', name, error);
    return false;
  }
}

function key(name: string): string {
  return `soundscape.${name}`;
}
