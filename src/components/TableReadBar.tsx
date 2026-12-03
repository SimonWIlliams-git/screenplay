import React, { useState } from "react";
import {
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Square,
  Users,
  Volume2,
  X,
} from "lucide-react";
import type { UiLanguage } from "../types";
import type { TableReadCue, VoiceCastConfig } from "../hooks/useTableRead";

interface TableReadCopy {
  narrator: string;
  narratorAction: string;
  ready: string;
  castHeading: (n: number) => string;
  noVoices: string;
  voicePitch: string;
  pitchDeep: string;
  pitchLow: string;
  pitchNormal: string;
  pitchBright: string;
  pitchHigh: string;
  previewVoice: string;
  sampleNarrator: string;
  sampleSpeaker: (s: string) => string;
  ttsUnavailable: string;
  cuesCount: (n: number) => string;
  prevCue: string;
  nextCue: string;
  pause: string;
  resume: string;
  play: string;
  playbackSpeed: string;
  actionToggle: string;
  voicesBtn: (n: number) => string;
  closeTitle: string;
}

const TABLE_READ_COPY: Record<UiLanguage, TableReadCopy> = {
  en: {
    narrator: "NARRATOR",
    narratorAction: "NARRATOR (Action)",
    ready: "Ready for Table Read",
    castHeading: (n) => `Voice Casting (${n} characters + Narrator)`,
    noVoices: "No OS TTS voices detected in this WebView.",
    voicePitch: "Voice pitch",
    pitchDeep: "Deep",
    pitchLow: "Low",
    pitchNormal: "Normal",
    pitchBright: "Bright",
    pitchHigh: "High",
    previewVoice: "Preview voice",
    sampleNarrator: "Interior. Projection room. Night.",
    sampleSpeaker: (s) => `Hello, I am ${s}.`,
    ttsUnavailable: "Speech synthesis unavailable",
    cuesCount: (n) => `${n} cues`,
    prevCue: "Previous cue",
    nextCue: "Next cue",
    pause: "Pause",
    resume: "Resume",
    play: "Play",
    playbackSpeed: "Playback speed",
    actionToggle: "Action",
    voicesBtn: (n) => `Voices (${n})`,
    closeTitle: "Close Table Read",
  },
  it: {
    narrator: "NARRATORE",
    narratorAction: "NARRATORE (Azione)",
    ready: "Pronto per Table Read",
    castHeading: (n) => `Cast Voci (${n} personaggi + Narratore)`,
    noVoices: "Nessuna voce TTS di sistema rilevata nel WebView.",
    voicePitch: "Tono voce",
    pitchDeep: "Grave",
    pitchLow: "Basso",
    pitchNormal: "Normale",
    pitchBright: "Chiaro",
    pitchHigh: "Acuto",
    previewVoice: "Ascolta anteprima voce",
    sampleNarrator: "Interno. Sala di proiezione. Notte.",
    sampleSpeaker: (s) => `Ciao, sono ${s}.`,
    ttsUnavailable: "Sintesi vocale non disponibile",
    cuesCount: (n) => `${n} battute/blocchi`,
    prevCue: "Blocco precedente",
    nextCue: "Blocco successivo",
    pause: "Pausa",
    resume: "Riprendi",
    play: "Leggi",
    playbackSpeed: "Velocità lettura",
    actionToggle: "Azione",
    voicesBtn: (n) => `Voci (${n})`,
    closeTitle: "Chiudi Table Read",
  },
  es: {
    narrator: "NARRADOR",
    narratorAction: "NARRADOR (Acción)",
    ready: "Listo para Lectura de Guion",
    castHeading: (n) => `Reparto de Voces (${n} personajes + Narrador)`,
    noVoices: "No se detectaron voces TTS del sistema en este WebView.",
    voicePitch: "Tono de voz",
    pitchDeep: "Grave",
    pitchLow: "Bajo",
    pitchNormal: "Normal",
    pitchBright: "Claro",
    pitchHigh: "Agudo",
    previewVoice: "Escuchar vista previa",
    sampleNarrator: "Interior. Sala de proyección. Noche.",
    sampleSpeaker: (s) => `Hola, soy ${s}.`,
    ttsUnavailable: "Síntesis de voz no disponible",
    cuesCount: (n) => `${n} bloques`,
    prevCue: "Bloque anterior",
    nextCue: "Bloque siguiente",
    pause: "Pausa",
    resume: "Reanudar",
    play: "Leer",
    playbackSpeed: "Velocidad de lectura",
    actionToggle: "Acción",
    voicesBtn: (n) => `Voces (${n})`,
    closeTitle: "Cerrar Table Read",
  },
  fr: {
    narrator: "NARRATEUR",
    narratorAction: "NARRATEUR (Action)",
    ready: "Prêt pour la lecture",
    castHeading: (n) => `Distribution des voix (${n} personnages + Narrateur)`,
    noVoices: "Aucune voix TTS système détectée dans cette WebView.",
    voicePitch: "Hauteur de voix",
    pitchDeep: "Très grave",
    pitchLow: "Grave",
    pitchNormal: "Normal",
    pitchBright: "Clair",
    pitchHigh: "Aigu",
    previewVoice: "Écouter un aperçu",
    sampleNarrator: "Intérieur. Salle de projection. Nuit.",
    sampleSpeaker: (s) => `Bonjour, je suis ${s}.`,
    ttsUnavailable: "Synthèse vocale indisponible",
    cuesCount: (n) => `${n} répliques`,
    prevCue: "Bloc précédent",
    nextCue: "Bloc suivant",
    pause: "Pause",
    resume: "Reprendre",
    play: "Lire",
    playbackSpeed: "Vitesse de lecture",
    actionToggle: "Action",
    voicesBtn: (n) => `Voix (${n})`,
    closeTitle: "Fermer Table Read",
  },
  de: {
    narrator: "ERZÄHLER",
    narratorAction: "ERZÄHLER (Handlung)",
    ready: "Bereit für Table Read",
    castHeading: (n) => `Stimmenverteilung (${n} Figuren + Erzähler)`,
    noVoices: "Keine System-TTS-Stimmen in dieser WebView erkannt.",
    voicePitch: "Stimmhöhe",
    pitchDeep: "Sehr tief",
    pitchLow: "Tief",
    pitchNormal: "Normal",
    pitchBright: "Hell",
    pitchHigh: "Hoch",
    previewVoice: "Stimme anhören",
    sampleNarrator: "Innen. Vorführraum. Nacht.",
    sampleSpeaker: (s) => `Hallo, ich bin ${s}.`,
    ttsUnavailable: "Sprachausgabe nicht verfügbar",
    cuesCount: (n) => `${n} Blöcke`,
    prevCue: "Vorheriger Block",
    nextCue: "Nächster Block",
    pause: "Pause",
    resume: "Fortsetzen",
    play: "Lesen",
    playbackSpeed: "Lesegeschwindigkeit",
    actionToggle: "Handlung",
    voicesBtn: (n) => `Stimmen (${n})`,
    closeTitle: "Table Read schließen",
  },
  pt: {
    narrator: "NARRADOR",
    narratorAction: "NARRADOR (Ação)",
    ready: "Pronto para Leitura de Mesa",
    castHeading: (n) => `Elenco de Vozes (${n} personagens + Narrador)`,
    noVoices: "Nenhuma voz TTS do sistema detectada neste WebView.",
    voicePitch: "Tom de voz",
    pitchDeep: "Grave",
    pitchLow: "Baixo",
    pitchNormal: "Normal",
    pitchBright: "Claro",
    pitchHigh: "Agudo",
    previewVoice: "Ouvir prévia da voz",
    sampleNarrator: "Interior. Sala de projeção. Noite.",
    sampleSpeaker: (s) => `Olá, eu sou ${s}.`,
    ttsUnavailable: "Síntese de voz indisponível",
    cuesCount: (n) => `${n} falas/blocos`,
    prevCue: "Bloco anterior",
    nextCue: "Próximo bloco",
    pause: "Pausar",
    resume: "Retomar",
    play: "Ler",
    playbackSpeed: "Velocidade de leitura",
    actionToggle: "Ação",
    voicesBtn: (n) => `Vozes (${n})`,
    closeTitle: "Fechar Table Read",
  },
};

export const TableReadBar: React.FC<{
  language: UiLanguage;
  supported: boolean;
  voices: SpeechSynthesisVoice[];
  characters: string[];
  effectiveCast: Record<string, VoiceCastConfig>;
  isPlaying: boolean;
  isPaused: boolean;
  rate: number;
  includeAction: boolean;
  includeParentheticals: boolean;
  currentCueIdx: number;
  totalCues: number;
  activeCue: TableReadCue | null;
  selectedBlockIndex: number;
  onPlay: () => void;
  onPause: () => void;
  onStop: () => void;
  onPrev: () => void;
  onNext: () => void;
  onChangeRate: (r: number) => void;
  onToggleAction: (v: boolean) => void;
  onToggleParentheticals: (v: boolean) => void;
  onUpdateVoice: (speaker: string, cfg: VoiceCastConfig) => void;
  onPreviewVoice: (speaker: string, sample: string) => void;
  onClose: () => void;
}> = ({
  language,
  supported,
  voices,
  characters,
  effectiveCast,
  isPlaying,
  isPaused,
  rate,
  includeAction,
  includeParentheticals,
  currentCueIdx,
  totalCues,
  activeCue,
  onPlay,
  onPause,
  onStop,
  onPrev,
  onNext,
  onChangeRate,
  onToggleAction,
  onToggleParentheticals,
  onUpdateVoice,
  onPreviewVoice,
  onClose,
}) => {
  const copy = TABLE_READ_COPY[language] ?? TABLE_READ_COPY.en;
  const [showCastDrawer, setShowCastDrawer] = useState(false);

  const speakerDisplay = activeCue
    ? activeCue.speaker === "__NARRATOR__"
      ? copy.narrator
      : activeCue.speaker
    : copy.ready;

  const castList = ["__NARRATOR__", ...characters];

  return (
    <div className="table-read-dock">
      {showCastDrawer && (
        <div className="table-read-cast-drawer">
          <div className="table-read-cast-head">
            <span>
              <Users size={13} /> {copy.castHeading(characters.length)}
            </span>
            <button
              className="btn"
              style={{ padding: "2px 6px", fontSize: 11 }}
              onClick={() => setShowCastDrawer(false)}
            >
              <X size={12} />
            </button>
          </div>
          {voices.length === 0 ? (
            <div style={{ padding: 10, fontSize: 12, color: "var(--text-muted)" }}>
              {copy.noVoices}
            </div>
          ) : (
            <div className="table-read-cast-rows">
              {castList.map((speaker) => {
                const cfg = effectiveCast[speaker] ?? {
                  voiceURI: voices[0]?.voiceURI ?? "",
                  pitch: 1.0,
                };
                const label =
                  speaker === "__NARRATOR__" ? copy.narratorAction : speaker;
                return (
                  <div key={speaker} className="table-read-cast-row">
                    <span className="table-read-cast-name" title={label}>
                      {label}
                    </span>
                    <select
                      className="select-control"
                      style={{ flex: 1, minWidth: 160, fontSize: 11.5 }}
                      value={cfg.voiceURI}
                      onChange={(e) =>
                        onUpdateVoice(speaker, { ...cfg, voiceURI: e.target.value })
                      }
                    >
                      {voices.map((v) => (
                        <option key={v.voiceURI} value={v.voiceURI}>
                          {v.name} ({v.lang})
                        </option>
                      ))}
                    </select>
                    <select
                      className="select-control"
                      style={{ width: 90, fontSize: 11.5 }}
                      value={String(cfg.pitch)}
                      onChange={(e) =>
                        onUpdateVoice(speaker, {
                          ...cfg,
                          pitch: parseFloat(e.target.value),
                        })
                      }
                      title={copy.voicePitch}
                    >
                      <option value="0.84">{copy.pitchDeep}</option>
                      <option value="0.93">{copy.pitchLow}</option>
                      <option value="1">{copy.pitchNormal}</option>
                      <option value="1.06">{copy.pitchBright}</option>
                      <option value="1.15">{copy.pitchHigh}</option>
                    </select>
                    <button
                      type="button"
                      className="btn"
                      style={{ padding: "3px 7px" }}
                      title={copy.previewVoice}
                      onClick={() =>
                        onPreviewVoice(
                          speaker,
                          speaker === "__NARRATOR__"
                            ? copy.sampleNarrator
                            : copy.sampleSpeaker(speaker)
                        )
                      }
                    >
                      <Play size={11} />
                    </button>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      <div className="table-read-bar">
        <div className="table-read-brand">
          <Volume2 size={15} className="table-read-icon" />
          <div className="table-read-status">
            <span className="table-read-speaker">{speakerDisplay}</span>
            <span className="table-read-progress">
              {!supported
                ? copy.ttsUnavailable
                : currentCueIdx >= 0
                ? `${currentCueIdx + 1} / ${totalCues}`
                : copy.cuesCount(totalCues)}
            </span>
          </div>
        </div>

        <div className="table-read-controls">
          <button
            className="btn"
            disabled={!supported || totalCues === 0}
            onClick={onPrev}
            title={copy.prevCue}
          >
            <SkipBack size={13} />
          </button>
          {isPlaying ? (
            <button
              className="btn primary"
              onClick={onPause}
              title={copy.pause}
            >
              <Pause size={14} />
              {copy.pause}
            </button>
          ) : (
            <button
              className="btn primary"
              disabled={!supported || totalCues === 0}
              onClick={onPlay}
              title={isPaused ? copy.resume : "Table Read"}
            >
              <Play size={14} />
              {isPaused ? copy.resume : copy.play}
            </button>
          )}
          <button
            className="btn"
            disabled={!isPlaying && !isPaused}
            onClick={onStop}
            title="Stop"
          >
            <Square size={13} />
          </button>
          <button
            className="btn"
            disabled={!supported || totalCues === 0}
            onClick={onNext}
            title={copy.nextCue}
          >
            <SkipForward size={13} />
          </button>
        </div>

        <div className="table-read-options">
          <select
            className="select-control"
            style={{ width: 68, fontSize: 11.5 }}
            value={String(rate)}
            onChange={(e) => onChangeRate(parseFloat(e.target.value))}
            title={copy.playbackSpeed}
          >
            <option value="0.85">0.85×</option>
            <option value="1">1.0×</option>
            <option value="1.15">1.15×</option>
            <option value="1.3">1.3×</option>
            <option value="1.5">1.5×</option>
          </select>

          <label className="table-read-toggle">
            <input
              type="checkbox"
              checked={includeAction}
              onChange={(e) => onToggleAction(e.target.checked)}
            />
            <span>{copy.actionToggle}</span>
          </label>

          <label className="table-read-toggle">
            <input
              type="checkbox"
              checked={includeParentheticals}
              onChange={(e) => onToggleParentheticals(e.target.checked)}
            />
            <span>(Paren.)</span>
          </label>

          <button
            className={`btn ${showCastDrawer ? "active" : ""}`}
            style={{ fontSize: 11.5, padding: "4px 9px" }}
            onClick={() => setShowCastDrawer((s) => !s)}
          >
            <Users size={13} />
            {copy.voicesBtn(characters.length)}
          </button>

          <button
            className="btn"
            style={{ padding: "4px 7px" }}
            onClick={() => {
              onStop();
              onClose();
            }}
            title={copy.closeTitle}
          >
            <X size={13} />
          </button>
        </div>
      </div>
    </div>
  );
};
