"use client";

import { useState, useRef, useCallback, useEffect } from "react";
import { Row, Col } from "react-bootstrap";
import Playlist from "@/components/Playlist";
import { getMusicModes } from "@/lib/chiptune-wasm";
import { formatTime } from "@/lib/format-time";
import { songKey, useSongs, type Song, type Track } from "@/lib/use-songs";

type Loop = "off" | "all" | "one";

const LOOP_LABELS: Record<Loop, string> = {
  off: "Loop: off",
  all: "Loop: whole playlist",
  one: "Loop: this song",
};

/** Track played after another one, skipping those known to be broken. */
function trackAfter(
  tracks: Track[],
  index: number,
  loop: Loop,
  isBroken: (track: Track) => boolean,
): Track | null {
  if (index < 0) return null;
  const following = tracks.slice(index + 1);
  if (loop === "all") following.push(...tracks.slice(0, index));
  return following.find((track) => !isBroken(track)) ?? null;
}

export default function HomeClient() {
  const [tracks, setTracks] = useState<Track[]>([]);
  const [currentId, setCurrentId] = useState<number | null>(null);
  const [dragOver, setDragOver] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [progress, setProgress] = useState(0);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [volume, setVolume] = useState(0.25);
  const [loop, setLoop] = useState<Loop>("off");
  const [mode, setMode] = useState('chiptune');
  const [modeNames, setModeNames] = useState<string[] | null>(null);
  const audioRef = useRef<HTMLAudioElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const progressTrackRef = useRef<HTMLDivElement>(null);
  const nextTrackId = useRef(1);
  /** Whether the current track has to play as soon as it is generated. */
  const wantPlay = useRef(false);

  const isPlaylist = tracks.length > 1;
  const currentIndex = tracks.findIndex((track) => track.id === currentId);
  const current = currentIndex >= 0 ? tracks[currentIndex] : null;
  const file = current?.file ?? null;
  // Looping over a single song is left to the audio element, which leaves no gap
  const loopSong = loop === "one" || (loop === "all" && !isPlaylist);

  const findNext = (known: Record<string, Song | undefined>) =>
    trackAfter(
      tracks,
      currentIndex,
      loop,
      (track) => !!known[songKey(track, mode)]?.error,
    );
  // The next song is generated in advance
  const songs = useSongs(
    (known) =>
      [current, loopSong ? null : findNext(known)].filter(
        (track): track is Track => track !== null,
      ),
    mode,
  );
  const next = findNext(songs);

  const song = current ? songs[songKey(current, mode)] : undefined;
  const songInfo = song?.info ?? null;
  const audioUrl = song?.url ?? null;
  const metaError = song?.error?.phase === "metadata" ? song.error.message : "";
  const errorMsg = song?.error?.phase === "wav" ? song.error.message : "";
  const metaPending = !!current && !songInfo && !song?.error;
  const generating = !!songInfo && !audioUrl && !song?.error;

  useEffect(() => {
    getMusicModes().then((names) => {
      if (names.length > 0) setModeNames(names);
    });
  }, []);

  useEffect(() => {
    if (audioRef.current) audioRef.current.volume = volume;
  }, [volume]);

  // The audio element is the same for all the songs: browsers let it start the next one by
  // itself because the user started the first one.
  useEffect(() => {
    const audio = audioRef.current;
    if (!audio) return;
    if (!audioUrl) {
      if (audio.hasAttribute("src")) {
        audio.removeAttribute("src");
        audio.load();
      }
      return;
    }
    audio.src = audioUrl;
    if (wantPlay.current) audio.play().catch(() => {});
  }, [audioUrl]);

  // Do not stop the playlist on a file that cannot be played
  const nextId = next?.id ?? null;
  const broken = !!song?.error;
  useEffect(() => {
    if (broken && wantPlay.current && nextId !== null) setCurrentId(nextId);
  }, [broken, nextId]);

  const addFiles = useCallback((files: FileList | null) => {
    if (!files || files.length === 0) return;
    const added = Array.from(files, (f) => ({
      id: nextTrackId.current++,
      file: f,
    }));
    setTracks((prev) => [...prev, ...added]);
    setCurrentId((id) => id ?? added[0].id);
  }, []);

  const handleDrop = useCallback(
    (e: React.DragEvent) => {
      e.preventDefault();
      setDragOver(false);
      addFiles(e.dataTransfer.files);
    },
    [addFiles],
  );

  const playTrack = (track: Track) => {
    const audio = audioRef.current;
    // A broken track is only selected, to show what is wrong
    wantPlay.current = !songs[songKey(track, mode)]?.error;
    if (track.id !== currentId) {
      setCurrentId(track.id);
    } else if (audio && audioUrl) {
      audio.currentTime = 0;
      audio.play().catch(() => {});
    }
  };

  const removeTrack = (track: Track) => {
    const left = tracks.filter((t) => t.id !== track.id);
    if (track.id === currentId) {
      // The following one takes its place
      const replacement = left[Math.min(currentIndex, left.length - 1)];
      if (!replacement) wantPlay.current = false;
      setCurrentId(replacement?.id ?? null);
    }
    setTracks(left);
  };

  const clearTracks = () => {
    wantPlay.current = false;
    setTracks([]);
    setCurrentId(null);
  };

  /** Move without changing whether music is playing. */
  const skipTo = (track: Track | null) => {
    if (track) setCurrentId(track.id);
  };

  const goBack = () => {
    const audio = audioRef.current;
    const previous =
      tracks[currentIndex - 1] ??
      (loop === "all" ? tracks[tracks.length - 1] : null);
    // Like other players: first go back to the start of the song
    if (audio && (audio.currentTime > 3 || !previous)) audio.currentTime = 0;
    else skipTo(previous);
  };

  const handleEnded = () => {
    if (next) {
      setCurrentId(next.id);
      return;
    }
    wantPlay.current = false;
    if (audioRef.current) audioRef.current.currentTime = 0;
    setProgress(0);
  };

  const resetPosition = () => {
    setPlaying(false);
    setProgress(0);
    setCurrentTime(0);
    setDuration(0);
  };

  const changeMode = (name: string) => {
    wantPlay.current = false;
    setMode(name);
  };

  const togglePlay = () => {
    const audio = audioRef.current;
    if (!audio) return;
    if (playing) {
      audio.pause();
    } else {
      wantPlay.current = true;
      audio.play().catch(() => {});
    }
  };

  const seekOnClick = (e: React.MouseEvent<HTMLDivElement>) => {
    const audio = audioRef.current;
    const el = progressTrackRef.current;
    if (!audio || !el || !audio.duration) return;
    const rect = el.getBoundingClientRect();
    audio.currentTime = ((e.clientX - rect.left) / rect.width) * audio.duration;
  };

  const cycleLoop = () => {
    const order: Loop[] = isPlaylist ? ["off", "all", "one"] : ["off", "one"];
    const shown = !isPlaylist && loop === "all" ? "one" : loop;
    setLoop(order[(order.indexOf(shown) + 1) % order.length]);
  };

  const handleVolumeChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    setVolume(Number(e.target.value));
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
                    onDragEnter={(e) => {
                      e.preventDefault();
                      setDragOver(true);
                    }}
                    onDragLeave={() => setDragOver(false)}
                    onDragOver={(e) => e.preventDefault()}
                    onDrop={handleDrop}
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
                          Could not derive tune info: {metaError}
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

              {/* Loading bar */}
              {generating && (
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
              {errorMsg && (
                <Row className="gx-0 mb-3">
                  <Col xs={12}>
                    <div className="error-box">✖ ERROR: {errorMsg}</div>
                  </Col>
                </Row>
              )}

              {/* Player */}
              {/* eslint-disable-next-line jsx-a11y/media-has-caption */}
              <audio
                ref={audioRef}
                preload="metadata"
                loop={loopSong}
                onTimeUpdate={(e) => {
                  const audio = e.currentTarget;
                  setCurrentTime(audio.currentTime);
                  if (audio.duration)
                    setProgress((audio.currentTime / audio.duration) * 100);
                }}
                onLoadedMetadata={(e) => setDuration(e.currentTarget.duration)}
                onPlay={() => setPlaying(true)}
                onPause={(e) => {
                  setPlaying(false);
                  // Also sent at the end of a song, when the next one has to play
                  if (!e.currentTarget.ended) wantPlay.current = false;
                }}
                onEnded={handleEnded}
                onEmptied={resetPosition}
              />
              {audioUrl && (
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
                                : "CHIPTUNE READY"}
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

                            <div
                              ref={progressTrackRef}
                              className="progress-track"
                              onClick={seekOnClick}
                            >
                              <div
                                className="progress-fill"
                                style={{ width: `${progress}%` }}
                              />
                            </div>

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
                          <a
                            className="btn-download"
                            href={audioUrl}
                            download={`chiptune-${file?.name ?? "output"}.wav`}
                          >
                            ↓ DOWNLOAD WAV
                          </a>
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
