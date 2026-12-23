/** Creates an audio element that loops noise far below hearing, about 90 dB down. */
export function createCompanion(): HTMLAudioElement {
  const element = new Audio(URL.createObjectURL(quietNoise()));
  element.loop = true;
  return element;
}

/** Ten seconds of 16-bit mono noise that only ever uses the lowest bit, as a WAV file. */
function quietNoise(): Blob {
  const rate = 8000;
  const samples = Int16Array.from({ length: rate * 10 }, () => Math.round(Math.random()));
  const header = new DataView(new ArrayBuffer(44));
  const text = (offset: number, value: string) => {
    for (let i = 0; i < value.length; i++) header.setUint8(offset + i, value.charCodeAt(i));
  };
  text(0, 'RIFF');
  header.setUint32(4, 36 + samples.byteLength, true);
  text(8, 'WAVEfmt ');
  header.setUint32(16, 16, true);
  header.setUint16(20, 1, true);
  header.setUint16(22, 1, true);
  header.setUint32(24, rate, true);
  header.setUint32(28, rate * 2, true);
  header.setUint16(32, 2, true);
  header.setUint16(34, 16, true);
  text(36, 'data');
  header.setUint32(40, samples.byteLength, true);
  return new Blob([header, samples], { type: 'audio/wav' });
}
