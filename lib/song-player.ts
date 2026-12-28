import type { LiveSong } from "./live-song";
import { wavHeader } from "./wav-i16";

/** Song to play: `live` while it is generated, then `url` once the WAV is complete. */
export interface PlayableSong {
  key: string;
  durationSec: number;
  live?: LiveSong;
  url?: string;
}

/** Seconds scheduled in advance. Browsers wake up hidden pages only once per second. */
const AHEAD_SEC = 2.5;
const SLICE_SEC = 0.5;
const TICK_MS = 100;

interface Slice {
  node: AudioBufferSourceNode;
  /** When it plays, on the clock of the audio context. */
  time: number;
  /** Which part of the song it holds, in frames. */
  frame: number;
  count: number;
}

/**
 * Plays a song before it is complete.
 *
 * An audio element cannot play an unfinished WAV, so that a song still being generated goes
 * through Web Audio. Complete songs use the audio element, which keeps playing in the
 * background on phones and works with media keys. A song that started with Web Audio only moves
 * to the element when nobody can hear it: on a pause, a jump, or when the page gets hidden.
 */
export class SongPlayer {
  /** Called at the end of a song that does not loop. */
  onEnded: () => void = () => {};
  /** Called when the position or `playing` may have changed. */
  onChange: () => void = () => {};

  private wantPlay = false;
  private song: PlayableSong | null = null;
  private engine: "none" | "live" | "element" = "none";
  /** Position in seconds while no engine is running. */
  private position = 0;
  private volume = 1;
  private loop = false;

  private attachedUrl: string | null = null;
  /** Position to go to once the element knows its song. */
  private pendingSeek: number | null = null;
  /** Browsers may refuse an element that was never started by a click. */
  private elementAllowed = false;
  private silenceUrl: string | null = null;

  private context: AudioContext | null = null;
  private gain: GainNode | null = null;
  private live: LiveSong | null = null;
  private slices: Slice[] = [];
  /** Next frame to schedule, and when it has to play. */
  private cursor = 0;
  private nextTime = 0;
  private timer: ReturnType<typeof setInterval> | null = null;

  private readonly listeners = new AbortController();

  constructor(private readonly element: HTMLAudioElement) {
    const { signal } = this.listeners;
    const whenUsed = (handler: () => void) => () => {
      if (this.engine === "element") handler();
    };
    element.addEventListener("timeupdate", whenUsed(() => this.onChange()), {
      signal,
    });
    element.addEventListener(
      "loadedmetadata",
      () => {
        if (this.pendingSeek === null) return;
        element.currentTime = this.pendingSeek;
        this.pendingSeek = null;
      },
      { signal },
    );
    element.addEventListener("ended", whenUsed(() => this.finish()), { signal });
    // Paused by the system, for a call for instance
    element.addEventListener(
      "pause",
      whenUsed(() => {
        if (element.paused && !element.ended) this.pause();
      }),
      { signal },
    );
    document.addEventListener("visibilitychange", () => this.leaveLive(), {
      signal,
    });
  }

  destroy() {
    this.listeners.abort();
    this.setSong(null);
    if (this.silenceUrl) URL.revokeObjectURL(this.silenceUrl);
    void this.context?.close();
  }

  /** Whether music plays, or will as soon as there is some. */
  get playing(): boolean {
    return this.wantPlay;
  }

  /** Position in the song, in seconds. */
  get time(): number {
    if (this.engine === "element") {
      return this.pendingSeek ?? this.element.currentTime;
    }
    if (this.engine === "none" || !this.context || !this.live) {
      return this.position;
    }
    const now = this.context.currentTime;
    const rate = this.live.sampleRate;
    let frame = this.slices[0]?.frame ?? this.cursor;
    for (const slice of this.slices) {
      if (slice.time > now) break;
      frame = slice.frame + Math.min(slice.count, (now - slice.time) * rate);
    }
    return frame / rate;
  }

  /** Change the song, or tell what has become available of the current one. */
  setSong(song: PlayableSong | null) {
    const same = song !== null && song.key === this.song?.key;
    if (!same) {
      this.stop();
      this.position = 0;
    }
    this.song = song;

    if (this.engine === "none") {
      if (this.wantPlay) {
        // The silence of `askPermission` may still be playing: do not interrupt it
        if (!song?.url && this.attachedUrl !== this.silenceUrl) this.attach(null);
        this.start();
      } else {
        this.attach(song?.url ?? null);
      }
    } else if (this.engine === "live" && song?.live && song.live !== this.live) {
      // The generation had to start over
      this.startLive(song.live, this.time);
    }
    this.leaveLive();
    this.onChange();
  }

  /**
   * To call from a click when another song is about to be set: it will start by itself.
   */
  prepareToPlay() {
    this.wantPlay = true;
    this.askPermission();
  }

  play() {
    this.wantPlay = true;
    if (this.engine === "none") {
      if (!this.song?.url) this.askPermission();
      this.start();
    }
    this.onChange();
  }

  pause() {
    this.wantPlay = false;
    this.position = this.time;
    this.stop();
    if (this.song?.url) this.attach(this.song.url);
    this.onChange();
  }

  seek(seconds: number) {
    const duration = this.song?.durationSec ?? 0;
    const target = Math.min(Math.max(seconds, 0), duration);
    if (this.engine === "element") {
      this.seekElement(target);
    } else {
      this.position = target;
      if (this.engine === "live") this.start();
    }
    this.onChange();
  }

  setVolume(volume: number) {
    this.volume = volume;
    this.element.volume = volume;
    if (this.gain) this.gain.gain.value = volume;
  }

  setLoop(loop: boolean) {
    if (loop === this.loop) return;
    this.loop = loop;
    this.element.loop = loop && this.engine === "element";
    if (this.engine === "live" && this.live?.complete) {
      // What follows the end may already be scheduled
      const left = this.live.frames / this.live.sampleRate - this.time;
      if (left < AHEAD_SEC + SLICE_SEC) this.startLive(this.live, this.time);
    }
  }

  private start() {
    const song = this.song;
    if (song?.url) this.startElement(song.url);
    else if (song?.live) this.startLive(song.live, this.position);
  }

  /** Move to the audio element once the page is hidden and the song complete. */
  private leaveLive() {
    if (!document.hidden || this.engine !== "live" || !this.song?.url) return;
    this.position = this.time;
    this.start();
  }

  private stop() {
    this.stopLive();
    if (this.engine === "element") this.element.pause();
    this.engine = "none";
  }

  private finish() {
    this.stop();
    this.position = 0;
    this.onChange();
    this.onEnded();
  }

  // Audio element

  private attach(url: string | null) {
    if (url === this.attachedUrl) return;
    this.attachedUrl = url;
    this.pendingSeek = null;
    if (url) {
      this.element.src = url;
    } else {
      this.element.removeAttribute("src");
      this.element.load();
    }
  }

  private seekElement(seconds: number) {
    if (this.element.readyState >= HTMLMediaElement.HAVE_METADATA) {
      this.pendingSeek = null;
      // Going where it already is would still make a small gap
      if (Math.abs(this.element.currentTime - seconds) > 0.02) {
        this.element.currentTime = seconds;
      }
    } else {
      this.pendingSeek = seconds;
    }
  }

  private startElement(url: string) {
    this.stopLive();
    this.engine = "element";
    this.attach(url);
    this.element.loop = this.loop;
    this.seekElement(this.position);
    this.element.play().then(
      () => {
        this.elementAllowed = true;
      },
      (e: unknown) => {
        // Otherwise it has only been interrupted by another song
        if (e instanceof DOMException && e.name === "NotAllowedError") {
          this.pause();
        }
      },
    );
  }

  /** Make the most of a click: both engines may have to start later without one. */
  private askPermission() {
    const context = this.openContext();
    void context.resume().then(() => {
      if (this.engine !== "live") void context.suspend();
    });
    if (this.elementAllowed || this.engine === "element") return;
    this.silenceUrl ??= URL.createObjectURL(
      new Blob([wavHeader(4000, 8000), new Uint8Array(4000)], {
        type: "audio/wav",
      }),
    );
    this.attach(this.silenceUrl);
    this.element.loop = false;
    this.element.play().then(
      () => {
        this.elementAllowed = true;
      },
      () => {},
    );
  }

  // Web Audio

  private openContext(sampleRate = 44_100): AudioContext {
    if (!this.context) {
      // At the rate of the songs, as slices converted one by one would not join
      this.context = new AudioContext({ sampleRate });
      this.gain = this.context.createGain();
      this.gain.gain.value = this.volume;
      this.gain.connect(this.context.destination);
    }
    return this.context;
  }

  private startLive(live: LiveSong, seconds: number) {
    this.stopLive();
    this.engine = "live";
    this.live = live;
    this.cursor = Math.round(seconds * live.sampleRate);
    this.nextTime = 0;
    void this.openContext(live.sampleRate).resume();
    this.timer = setInterval(() => {
      this.schedule();
      this.onChange();
    }, TICK_MS);
    this.schedule();
  }

  private stopLive() {
    if (this.timer !== null) clearInterval(this.timer);
    this.timer = null;
    for (const { node } of this.slices) {
      node.stop();
      node.disconnect();
    }
    this.slices = [];
    if (this.live) void this.context?.suspend();
    this.live = null;
  }

  private schedule() {
    const { context, gain, live } = this;
    if (!context || !gain || !live) return;
    const now = context.currentTime;
    const rate = live.sampleRate;

    while (this.nextTime < now + AHEAD_SEC) {
      if (live.complete && this.cursor >= live.frames) {
        if (!this.loop || live.frames === 0) break;
        this.cursor = 0;
      }
      const count = Math.min(
        live.frames - this.cursor,
        Math.round(SLICE_SEC * rate),
      );
      // Not generated yet
      if (count <= 0) break;

      const buffer = context.createBuffer(2, count, rate);
      live.read(this.cursor, buffer.getChannelData(0), buffer.getChannelData(1));
      const node = context.createBufferSource();
      node.buffer = buffer;
      node.connect(gain);
      if (this.nextTime < now) this.nextTime = now + 0.05;
      // On an exact sample, so that slices join without a click
      const time = Math.round(this.nextTime * rate) / rate;
      node.start(time);
      this.slices.push({ node, time, frame: this.cursor, count });
      this.cursor += count;
      this.nextTime = time + count / rate;
    }

    while (this.slices.length > 1 && this.slices[1].time <= now) {
      this.slices.shift();
    }
    if (
      live.complete &&
      !this.loop &&
      this.cursor >= live.frames &&
      now >= this.nextTime
    ) {
      this.finish();
    }
  }
}
