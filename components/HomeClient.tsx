"use client";

import { useState, useRef, useCallback, useEffect } from "react";
import { Row, Col } from "react-bootstrap";
import Playlist from "@/components/Playlist";
import { getMusicModes } from "@/lib/chiptune-wasm";
import { formatTime } from "@/lib/format-time";
import { loadSetting, saveSetting } from "@/lib/settings";
import { SongPlayer } from "@/lib/song-player";
import {
  isBroken,
  songKey,
  useSongs,
  type Songs,
  type Track,
} from "@/lib/use-songs";

type Loop = "off" | "all" | "one";

const LOOP_LABELS: Record<Loop, string> = {
  off: "Loop: off",
  all: "Loop: whole playlist",
  one: "Loop: this song",
};

const DEFAULT_MODE = "chiptune";
/** Seconds skipped by the arrow keys. */
const SEEK_STEP_SEC = 5;
/** Waits before asking the engine again for its modes. */
const MODES_RETRY_MS = [500, 2000];

/** Track played after another one, skipping those known to be broken. */
function trackAfter(
  tracks: Track[],
  index: number,
  loop: Loop,
  skip: (track: Track) => boolean,
): Track | null {
  if (index < 0) return null;
  const following = tracks.slice(index + 1);
  if (loop === "all") following.push(...tracks.slice(0, index));
  return following.find((track) => !skip(track)) ?? null;
}

export default function HomeClient() {
  const [tracks, setTracks] = useState<Track[]>([]);
  const [currentId, setCurrentId] = useState<number | null>(null);
  const [dragOver, setDragOver] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [volume, setVolume] = useState(0.25);
  const [loop, setLoop] = useState<Loop>("off");
  const [mode, setMode] = useState(DEFAULT_MODE);
  const [modeNames, setModeNames] = useState<string[] | null>(null);
  const [modesFailed, setModesFailed] = useState(false);
  const audioRef = useRef<HTMLAudioElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const playerRef = useRef<SongPlayer | null>(null);
  const nextTrackId = useRef(1);

  const isPlaylist = tracks.length > 1;
  const currentIndex = tracks.findIndex((track) => track.id === currentId);
  const current = currentIndex >= 0 ? tracks[currentIndex] : null;
  const file = current?.file ?? null;
  const loopSong = loop === "one" || (loop === "all" && !isPlaylist);

  const findNext = (known: Songs) =>
    trackAfter(tracks, currentIndex, loop, (track) =>
      isBroken(known[songKey(track, mode)]),
    );
  // The next song is generated in advance
  const { songs, retry } = useSongs(
    (known) =>
      [current, loopSong ? null : findNext(known)].filter(
        (track): track is Track => track !== null,
      ),
    mode,
  );
  const next = findNext(songs);

  const currentKey = current ? songKey(current, mode) : null;
  const song = currentKey ? songs[currentKey] : undefined;
  const songInfo = song?.info ?? null;
  const duration = songInfo?.totalDurationSec ?? 0;
  const audioUrl = song?.url ?? null;
  const live = song?.live;
  const playable = !!songInfo && !song?.error && (!!live || !!audioUrl);
  const percent = Math.round((song?.progress ?? 0) * 100);
  const metaError = song?.error?.phase === "metadata" ? song.error.message : "";
  const errorMsg = song?.error && !metaError ? song.error.message : "";
  const metaPending = !!current && !songInfo && !song?.error;

  const loadModes = useCallback(async () => {
    setModesFailed(false);
    for (let attempt = 0; ; attempt++) {
      try {
        const names = await getMusicModes();
        setModeNames(names);
        // The saved one may come from another version
        setMode((m) => (names.includes(m) ? m : DEFAULT_MODE));
        return;
      } catch {
        const delay = MODES_RETRY_MS[attempt];
        if (delay === undefined) break;
        await new Promise((resolve) => setTimeout(resolve, delay));
      }
    }
    setModesFailed(true);
  }, []);

  useEffect(() => {
    const savedVolume = parseFloat(loadSetting("volume") ?? "");
    if (savedVolume >= 0 && savedVolume <= 1) setVolume(savedVolume);
    const savedMode = loadSetting("mode");
    if (savedMode) setMode(savedMode);
    void loadModes();
  }, [loadModes]);

  useEffect(() => {
    if (!audioRef.current) return;
    const player = new SongPlayer(audioRef.current);
    player.onChange = () => {
      setPlaying(player.playing);
      setCurrentTime(player.time);
    };
    playerRef.current = player;
    return () => {
      playerRef.current = null;
      player.destroy();
    };
  }, []);

  useEffect(() => {
    playerRef.current?.setVolume(volume);
  }, [volume]);

  useEffect(() => {
    playerRef.current?.setLoop(loopSong);
  }, [loopSong]);

  useEffect(() => {
    playerRef.current?.setSong(
      currentKey
        ? {
            key: currentKey,
            durationSec: duration,
            live,
            url: audioUrl ?? undefined,
          }
        : null,
    );
  }, [currentKey, duration, live, audioUrl]);

  // Do not stop the playlist on a file that cannot be played
  const nextId = next?.id ?? null;
  const failed = !!song?.error;
  const broken = isBroken(song);
  useEffect(() => {
    if (!failed || !playerRef.current?.playing) return;
    if (broken && nextId !== null) setCurrentId(nextId);
    else playerRef.current.pause();
  }, [failed, broken, nextId]);

  const addFiles = useCallback((files: FileList | null) => {
    if (!files || files.length === 0) return;
    const added = Array.from(files, (f) => ({
      id: nextTrackId.current++,
      file: f,
    }));
    setTracks((prev) => [...prev, ...added]);
    setCurrentId((id) => id ?? added[0].id);
  }, []);

  // Files can be dropped anywhere: beside the drop zone, the browser would open them and lose
  // the playlist
  useEffect(() => {
    const ac = new AbortController();
    const onFiles =
      (handler: (e: DragEvent) => void) =>
      (e: DragEvent) => {
        if (!e.dataTransfer?.types.includes("Files")) return;
        e.preventDefault();
        handler(e);
      };
    const { signal } = ac;
    window.addEventListener("dragover", onFiles(() => setDragOver(true)), {
      signal,
    });
    window.addEventListener(
      "dragleave",
      // Only when leaving the window, not when moving over another part of the page
      (e) => {
        if (!e.relatedTarget) setDragOver(false);
      },
      { signal },
    );
    window.addEventListener(
      "drop",
      onFiles((e) => {
        setDragOver(false);
        addFiles(e.dataTransfer?.files ?? null);
      }),
      { signal },
    );
    return () => ac.abort();
  }, [addFiles]);

  const playTrack = (track: Track) => {
    const player = playerRef.current;
    if (!player) return;
    const key = songKey(track, mode);
    if (isBroken(songs[key])) {
      // Only selected, to show what is wrong
      player.pause();
      setCurrentId(track.id);
      return;
    }
    if (songs[key]?.error) retry(key);
    if (track.id === currentId) {
      player.seek(0);
      player.play();
    } else {
      player.prepareToPlay();
      setCurrentId(track.id);
    }
  };

  const removeTrack = (track: Track) => {
    const left = tracks.filter((t) => t.id !== track.id);
    if (track.id === currentId) {
      // The following one takes its place
      const replacement = left[Math.min(currentIndex, left.length - 1)];
      if (!replacement) playerRef.current?.pause();
      setCurrentId(replacement?.id ?? null);
    }
    setTracks(left);
  };

  const clearTracks = () => {
    playerRef.current?.pause();
    setTracks([]);
    setCurrentId(null);
  };

  /** Move without changing whether music is playing. */
  const skipTo = (track: Track | null) => {
    if (track) setCurrentId(track.id);
  };

  const goBack = () => {
    const player = playerRef.current;
    const previous =
      tracks[currentIndex - 1] ??
      (loop === "all" ? tracks[tracks.length - 1] : null);
    // Like other players: first go back to the start of the song
    if (player && (player.time > 3 || !previous)) player.seek(0);
    else skipTo(previous);
  };

  const seek = (seconds: number) => playerRef.current?.seek(seconds);

  const changeMode = (name: string) => {
    playerRef.current?.pause();
    setMode(name);
    saveSetting("mode", name);
  };

  const togglePlay = () => {
    const player = playerRef.current;
    if (player?.playing) player.pause();
    else player?.play();
  };

  const seekWithKeys = (e: React.KeyboardEvent<HTMLInputElement>) => {
    const steps: Record<string, number> = {
      ArrowLeft: -SEEK_STEP_SEC,
      ArrowDown: -SEEK_STEP_SEC,
      ArrowRight: SEEK_STEP_SEC,
      ArrowUp: SEEK_STEP_SEC,
    };
    const step = steps[e.key];
    if (step === undefined) return;
    e.preventDefault();
    seek((playerRef.current?.time ?? 0) + step);
  };

  useEffect(() => {
    if (!playerRef.current) return;
    playerRef.current.onEnded = () => {
      if (next) setCurrentId(next.id);
      else playerRef.current?.pause();
    };
  });

  // Media keys, headphones and lock screen
  useEffect(() => {
    if (!("mediaSession" in navigator)) return;
    const session = navigator.mediaSession;
    session.metadata =
      file && playable
        ? new MediaMetadata({
            title: file.name,
            artist: `Chiptunomatic (${mode})`,
            artwork: [
              {
                src: `${process.env.NEXT_PUBLIC_BASE_PATH ?? ""}/apple-icon.png`,
                sizes: "192x192",
                type: "image/png",
              },
            ],
          })
        : null;
    if (!file) session.playbackState = "none";
    else session.playbackState = playing ? "playing" : "paused";
  }, [file, mode, playable, playing]);

  useEffect(() => {
    if (!("mediaSession" in navigator)) return;
    const handlers: [MediaSessionAction, MediaSessionActionHandler | null][] = [
      ["play", () => playerRef.current?.play()],
      ["pause", () => playerRef.current?.pause()],
      ["previoustrack", isPlaylist ? goBack : null],
      ["nexttrack", next ? () => skipTo(next) : null],
      ["seekto", (e) => seek(e.seekTime ?? 0)],
    ];
    for (const [action, handler] of handlers) {
      try {
        navigator.mediaSession.setActionHandler(action, handler);
      } catch {
        // Not known by this browser
      }
    }
  });

  const cycleLoop = () => {
    const order: Loop[] = isPlaylist ? ["off", "all", "one"] : ["off", "one"];
    const shown = !isPlaylist && loop === "all" ? "one" : loop;
    setLoop(order[(order.indexOf(shown) + 1) % order.length]);
  };

  const handleVolumeChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    setVolume(Number(e.target.value));
    saveSetting("volume", e.target.value);
  };

  return (
    <main>
      <Row className="gx-0 justify-content-center align-items-center">
        <Col xs={12}>
          <div className="terminal mx-auto">
            {/* Title bar */}
            <div className="title-bar d-flex align-items-center">
              <span className="title-dots d-flex">
                <span className="title-dot" />
                <span className="title-dot" />
                <span className="title-dot" />
              </span>
              <span>C:\CHIPTUNOMATIC.EXE</span>
            </div>

            <div className="content">
              {/* Logo */}
              <Row className="gx-0 mb-3">
                <Col xs={12}>
                  <header className="header text-center">
                    <h1 className="logo">CHIPTUNOMATIC</h1>
                    <p className="subtitle">► FILE → CHIPTUNE CONVERTER ◄</p>
                    <hr className="ruler" />
                  </header>
                </Col>
              </Row>

              {/* Drop zone */}
              <Row className="gx-0 mb-3">
                <Col xs={12}>
                  <div
                    className={`drop-zone d-flex align-items-center justify-content-center${dragOver ? " drag-over" : ""}`}
                    onClick={() => fileInputRef.current?.click()}
                  >
                    <input
                      ref={fileInputRef}
                      type="file"
                      multiple
                      style={{ display: "none" }}
                      onChange={(e) => {
                        addFiles(e.target.files);
                        // So that the same file can be picked again
                        e.target.value = "";
                      }}
                    />
                    <div className="drop-prompt text-center">
                      <span className="drop-icon d-block">▒▒▒</span>
                      <span className="drop-label d-block">
                        {isPlaylist ? "DROP MORE FILES" : "DROP ANY FILES HERE"}
                      </span>
                      <span className="drop-sub d-block">or click to browse</span>
                    </div>
                  </div>
                </Col>
              </Row>

              {tracks.length > 0 && (
                <Row className="gx-0 mb-3">
                  <Col xs={12}>
                    <Playlist
                      tracks={tracks}
                      currentId={currentId}
                      playing={playing}
                      songs={songs}
                      mode={mode}
                      onSelect={playTrack}
                      onRemove={removeTrack}
                      onClear={clearTracks}
                    />
                  </Col>
                </Row>
              )}

              {file && (metaPending || songInfo || metaError) && (
                <Row className="gx-0 mb-3">
                  <Col xs={12}>
                    <div className="song-meta-panel">
                      {metaPending && (
                        <p className="song-meta-status">
                          Scanning file header for tune parameters…
                        </p>
                      )}
                      {metaError && !metaPending && (
                        <p className="song-meta-error">
                          Could not use this file: {metaError}
                        </p>
                      )}
                      {songInfo && !metaPending && (
                        <dl className="song-meta-dl">
                          <div className="song-meta-row">
                            <dt>Root</dt>
                            <dd>{songInfo.rootNoteName}</dd>
                          </div>
                          <div className="song-meta-row">
                            <dt>Tempo</dt>
                            <dd>{songInfo.bpm} BPM</dd>
                          </div>
                          <div className="song-meta-row">
                            <dt>Chords</dt>
                            <dd>{songInfo.chordDescription}</dd>
                          </div>
                          <div className="song-meta-row">
                            <dt>Length</dt>
                            <dd>
                              {formatTime(songInfo.totalDurationSec)}
                              <span className="song-meta-sub">
                                {" "}
                                ({songInfo.totalBeats} beats)
                              </span>
                            </dd>
                          </div>
                        </dl>
                      )}
                    </div>
                  </Col>
                </Row>
              )}

              {/* Mode selector */}
              {file && modeNames && (
                <Row className="gx-0 mb-3">
                  <Col xs={12}>
                    <div className="mode-select-row d-flex align-items-center">
                      <span className="mode-select-label">MODE</span>
                      <select
                        className="mode-select"
                        value={mode}
                        onChange={(e) => changeMode(e.target.value)}
                        aria-label="Music mode"
                      >
                        {modeNames.map((name) => (
                          <option key={name} value={name}>
                            {name.toUpperCase()}
                          </option>
                        ))}
                      </select>
                    </div>
                  </Col>
                </Row>
              )}

              {modesFailed && (
                <Row className="gx-0 mb-3">
                  <Col xs={12}>
                    <div className="error-box">
                      ✖ The music engine could not be loaded.{" "}
                      <button
                        type="button"
                        className="btn-retry"
                        onClick={() => {
                          void loadModes();
                          if (currentKey && errorMsg) retry(currentKey);
                        }}
                      >
                        RETRY
                      </button>
                    </div>
                  </Col>
                </Row>
              )}

              {/* Loading bar, until the first notes */}
              {songInfo && !playable && !song?.error && (
                <Row className="gx-0 mb-3">
                  <Col xs={12}>
                    <div className="loading-section">
                      <Row className="gx-0 mb-1">
                        <Col xs={12}>
                          <div className="loading-bar">
                            <div className="loading-fill" />
                          </div>
                        </Col>
                      </Row>
                      <Row className="gx-0">
                        <Col xs={12}>
                          <span className="loading-text">
                            PROCESSING BINARY DATA
                            <span className="blink">_</span>
                          </span>
                        </Col>
                      </Row>
                    </div>
                  </Col>
                </Row>
              )}

              {/* Error */}
              {errorMsg && !modesFailed && (
                <Row className="gx-0 mb-3">
                  <Col xs={12}>
                    <div className="error-box">
                      ✖ ERROR: {errorMsg}{" "}
                      <button
                        type="button"
                        className="btn-retry"
                        onClick={() => currentKey && retry(currentKey)}
                      >
                        RETRY
                      </button>
                    </div>
                  </Col>
                </Row>
              )}

              {/* Player */}
              {/* eslint-disable-next-line jsx-a11y/media-has-caption */}
              <audio ref={audioRef} preload="auto" />
              {playable && (
                <Row className="gx-0 mb-3">
                  <Col xs={12}>
                    <div className="player">
                      <Row className="gx-0 mb-2">
                        <Col xs={12}>
                          <div className="player-header d-flex align-items-center">
                            <span className="note-icon">♪</span>
                            <span className="player-title">
                              {isPlaylist
                                ? `${currentIndex + 1}/${tracks.length} ${file?.name}`
                                : audioUrl
                                  ? "CHIPTUNE READY"
                                  : "COMPOSING…"}
                            </span>
                          </div>
                        </Col>
                      </Row>

                      <Row className="gx-0 mb-2">
                        <Col xs={12}>
                          <div className="player-controls d-flex align-items-center">
                            {isPlaylist && (
                              <button
                                className="btn-play"
                                onClick={goBack}
                                aria-label="Previous song"
                              >
                                ◀◀
                              </button>
                            )}

                            <button
                              className="btn-play"
                              onClick={togglePlay}
                              aria-label={playing ? "Pause" : "Play"}
                            >
                              {playing ? "[❙❙]" : "[▶]"}
                            </button>

                            {isPlaylist && (
                              <button
                                className="btn-play"
                                onClick={() => skipTo(next)}
                                disabled={!next}
                                aria-label="Next song"
                              >
                                ▶▶
                              </button>
                            )}

                            <button
                              className={`btn-loop${loop !== "off" ? " btn-loop--on" : ""}`}
                              onClick={cycleLoop}
                              aria-label={LOOP_LABELS[loop]}
                              title={LOOP_LABELS[loop]}
                            >
                              ↻{isPlaylist && loop === "one" ? "1" : ""}
                            </button>

                            <input
                              className="seek-slider"
                              type="range"
                              min={0}
                              max={duration}
                              step={0.1}
                              value={Math.min(currentTime, duration)}
                              onChange={(e) => seek(Number(e.target.value))}
                              onKeyDown={seekWithKeys}
                              aria-label="Position"
                              aria-valuetext={`${formatTime(currentTime)} of ${formatTime(duration)}`}
                              style={
                                {
                                  "--pos": `${duration ? (currentTime / duration) * 100 : 0}%`,
                                  "--ready": `${percent}%`,
                                } as React.CSSProperties
                              }
                            />

                            <span className="time-display">
                              {formatTime(currentTime)}&nbsp;/&nbsp;
                              {formatTime(duration)}
                            </span>

                            <div className="volume-control d-flex align-items-center flex-shrink-0">
                              <span className="volume-icon">
                                ◄{volume === 0 ? "x" : ")"}
                              </span>
                              <input
                                className="volume-slider"
                                type="range"
                                min={0}
                                max={1}
                                step={0.01}
                                value={volume}
                                onChange={handleVolumeChange}
                                aria-label="Volume"
                                style={
                                  {
                                    "--vol": `${volume * 100}%`,
                                  } as React.CSSProperties
                                }
                              />
                            </div>
                          </div>
                        </Col>
                      </Row>

                      <Row className="gx-0">
                        <Col xs={12}>
                          {audioUrl ? (
                            <a
                              className="btn-download"
                              href={audioUrl}
                              download={`${mode}-${file?.name ?? "output"}.wav`}
                            >
                              ↓ DOWNLOAD WAV
                            </a>
                          ) : (
                            <span
                              className="btn-download btn-download--wait"
                              role="progressbar"
                              aria-label="Composing"
                              aria-valuenow={percent}
                            >
                              COMPOSING {percent}%
                            </span>
                          )}
                        </Col>
                      </Row>
                    </div>
                  </Col>
                </Row>
              )}

              <Row className="gx-0">
                <Col xs={12}>
                  <p className="version">
                    v{process.env.NEXT_PUBLIC_CRATE_VERSION}
                  </p>
                </Col>
              </Row>

              <Row className="gx-0 mb-2">
                <Col xs={12}>
                  <p className="privacy-note">
                    No files are uploaded to any server. Your audio is
                    generated entirely in your browser on this device.
                  </p>
                </Col>
              </Row>
            </div>
          </div>
        </Col>
      </Row>
    </main>
  );
}
