"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import {
  ChiptunomaticGenerationError,
  generateSong,
  type ChiptuneSongInfo,
  type ErrorPhase,
} from "./chiptune-wasm";
import { LiveSong } from "./live-song";

export interface Track {
  id: number;
  file: File;
}

export interface Song {
  info?: ChiptuneSongInfo;
  /** Audio generated so far, from the first notes until the song is complete. */
  live?: LiveSong;
  /** How much of the song is generated, from 0 to 1. */
  progress?: number;
  /** Object URL of the WAV, only while the song is wanted. */
  url?: string;
  error?: { phase: ErrorPhase; message: string };
}

export type Songs = Record<string, Song | undefined>;

/** Waits before trying again when the engine fails, which may come from the network. */
const RETRY_DELAYS_MS = [500, 2000];

export function songKey(track: Track, mode: string): string {
  return `${track.id}:${mode}`;
}

/** Whether the file itself is the problem, so that trying again is pointless. */
export function isBroken(song: Song | undefined): boolean {
  return !!song?.error && song.error.phase !== "engine";
}

function toSongError(err: unknown): Song["error"] {
  return {
    phase: err instanceof ChiptunomaticGenerationError ? err.phase : "wav",
    message: err instanceof Error ? err.message : "unknown error",
  };
}

async function generateLive(
  track: Track,
  mode: string,
  signal: AbortSignal,
  update: (change: Partial<Song>) => void,
): Promise<LiveSong> {
  let live: LiveSong | null = null;
  let expectedFrames = 1;
  let shown = 0;
  await generateSong(track.file, mode, {
    signal,
    onStart: (info, sampleRateHz) => {
      live = new LiveSong(sampleRateHz);
      expectedFrames = info.totalDurationSec * sampleRateHz;
      update({ info });
    },
    onPcm: (pcm) => {
      if (!live) return;
      live.append(pcm);
      // Steps of 2 %, not to draw the page for every piece
      const progress =
        Math.floor(Math.min(1, live.frames / expectedFrames) * 50) / 50;
      if (live.frames * 2 === pcm.length || progress > shown) {
        shown = progress;
        update({ live, progress });
      }
    },
  });
  if (!live) throw new Error("the engine returned nothing");
  return live;
}

/**
 * Generates the wanted tracks one after the other, the first one having priority. A song takes
 * about 20 MB, so those that are no longer wanted are released. What is known about the other
 * songs is kept. `pickWanted` receives it, as which tracks are wanted depends on the broken ones.
 */
export function useSongs(
  pickWanted: (songs: Songs) => Track[],
  mode: string,
): { songs: Songs; retry: (key: string) => void } {
  const [songs, setSongs] = useState<Songs>({});
  const runningRef = useRef(new Map<string, AbortController>());
  const urlsRef = useRef(new Map<string, string>());

  const update = useCallback(
    (key: string, change: Partial<Song>) =>
      setSongs((prev) => ({ ...prev, [key]: { ...prev[key], ...change } })),
    [],
  );

  const wanted = pickWanted(songs);
  const wantedKeys = wanted.map((track) => songKey(track, mode));
  // The first one that is neither generated nor known to fail
  const todo = wanted.find((track) => {
    const song = songs[songKey(track, mode)];
    return !song?.url && !song?.error;
  });
  const todoKey = todo ? songKey(todo, mode) : null;

  useEffect(() => {
    const running = runningRef.current;
    const urls = urlsRef.current;

    running.forEach((ac, key) => {
      if (key === todoKey) return;
      running.delete(key);
      ac.abort();
      update(key, { live: undefined, progress: undefined });
    });
    urls.forEach((url, key) => {
      if (wantedKeys.includes(key)) return;
      urls.delete(key);
      URL.revokeObjectURL(url);
      update(key, { url: undefined, progress: undefined });
    });

    if (!todo || !todoKey || running.has(todoKey)) return;
    const ac = new AbortController();
    running.set(todoKey, ac);

    void (async () => {
      const change = (c: Partial<Song>) => {
        if (!ac.signal.aborted) update(todoKey, c);
      };
      for (let attempt = 0; !ac.signal.aborted; attempt++) {
        try {
          const live = await generateLive(todo, mode, ac.signal, change);
          if (ac.signal.aborted) return;
          live.complete = true;
          const url = URL.createObjectURL(live.toWav());
          urls.set(todoKey, url);
          running.delete(todoKey);
          change({ url, live: undefined, progress: 1 });
          return;
        } catch (err: unknown) {
          if (ac.signal.aborted) return;
          const error = toSongError(err);
          const delay = RETRY_DELAYS_MS[attempt];
          if (error?.phase !== "engine" || delay === undefined) {
            running.delete(todoKey);
            change({ error, live: undefined, progress: undefined });
            return;
          }
          await new Promise((resolve) => setTimeout(resolve, delay));
        }
      }
    })();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [todoKey, wantedKeys.join()]);

  useEffect(() => {
    const running = runningRef.current;
    const urls = urlsRef.current;
    return () => {
      running.forEach((ac) => ac.abort());
      running.clear();
      urls.forEach((url) => URL.revokeObjectURL(url));
      urls.clear();
    };
  }, []);

  const retry = useCallback(
    (key: string) => update(key, { error: undefined }),
    [update],
  );
  return { songs, retry };
}
