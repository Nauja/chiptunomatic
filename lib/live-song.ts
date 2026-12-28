import { PCM_CHANNELS, wavHeader } from "./wav-i16";

/** Song being generated: its audio can be read while more is added at the end. */
export class LiveSong {
  /** Stereo samples available so far. */
  frames = 0;
  /** Whether the end has been reached. */
  complete = false;
  private readonly chunks: Int16Array<ArrayBufferLike>[] = [];
  /** Position of each chunk, in frames. */
  private readonly starts: number[] = [];

  constructor(readonly sampleRate: number) {}

  append(pcm: Int16Array<ArrayBufferLike>) {
    this.chunks.push(pcm);
    this.starts.push(this.frames);
    this.frames += pcm.length / PCM_CHANNELS;
  }

  /** Copy samples from a position, as many as fit, into both channels. */
  read(from: number, left: Float32Array, right: Float32Array) {
    let chunk = this.starts.length - 1;
    while (chunk > 0 && this.starts[chunk] > from) chunk--;
    let at = (from - (this.starts[chunk] ?? 0)) * PCM_CHANNELS;
    for (let i = 0; i < left.length && chunk < this.chunks.length; ) {
      const pcm = this.chunks[chunk];
      for (; at < pcm.length && i < left.length; at += PCM_CHANNELS, i++) {
        left[i] = pcm[at] / 32768;
        right[i] = pcm[at + 1] / 32768;
      }
      chunk++;
      at = 0;
    }
  }

  toWav(): Blob {
    const bytes = this.chunks.reduce((sum, c) => sum + c.byteLength, 0);
    return new Blob(
      [wavHeader(bytes, this.sampleRate), ...(this.chunks as BlobPart[])],
      { type: "audio/wav" },
    );
  }
}
