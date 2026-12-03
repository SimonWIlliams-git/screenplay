import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { DocumentModel } from "../types";
import {
  buildTableReadCues,
  TABLE_READ_PITCH_CYCLE as PITCH_CYCLE,
  type TableReadCue,
  type VoiceCastConfig,
} from "../tableReadUtils";

export { buildTableReadCues, type TableReadCue, type VoiceCastConfig };

export function useTableRead(
  doc: DocumentModel | null,
  preferredLang: string,
  onActiveBlockChange?: (blockIndex: number) => void,
  enabled = true
) {
  const supported = typeof window !== "undefined" && "speechSynthesis" in window;
  const [voices, setVoices] = useState<SpeechSynthesisVoice[]>([]);
  const [isPlaying, setIsPlaying] = useState(false);
  const [isPaused, setIsPaused] = useState(false);
  const [rate, setRate] = useState(1.0);
  const [includeAction, setIncludeAction] = useState(true);
  const [includeParentheticals, setIncludeParentheticals] = useState(false);
  const [currentCueIdx, setCurrentCueIdx] = useState<number>(-1);
  const [castOverrides, setCastOverrides] = useState<Record<string, VoiceCastConfig>>({});

  const playingRef = useRef(false);
  const speakSeqRef = useRef(0);
  const speakTimerRef = useRef<number | null>(null);
  const cuesRef = useRef<TableReadCue[]>([]);
  const castMapRef = useRef<Record<string, VoiceCastConfig>>({});
  const voicesRef = useRef<SpeechSynthesisVoice[]>([]);
  const rateRef = useRef(rate);
  rateRef.current = rate;
  const activeBlockRef = useRef<number | null>(null);

  useEffect(() => {
    if (!supported || !enabled) return;
    const refresh = () => {
      const list = window.speechSynthesis.getVoices();
      if (list.length > 0) {
        setVoices(list);
        voicesRef.current = list;
      }
    };
    refresh();
    window.speechSynthesis.addEventListener?.("voiceschanged", refresh);
    return () => {
      speakSeqRef.current += 1;
      playingRef.current = false;
      if (speakTimerRef.current !== null) {
        window.clearTimeout(speakTimerRef.current);
        speakTimerRef.current = null;
      }
      window.speechSynthesis.removeEventListener?.("voiceschanged", refresh);
      window.speechSynthesis.cancel();
    };
  }, [supported, enabled]);

  const cues = useMemo(
    () => (enabled && doc ? buildTableReadCues(doc, includeAction, includeParentheticals) : []),
    [enabled, doc, includeAction, includeParentheticals]
  );
  cuesRef.current = cues;

  // Remap currentCueIdx safely when cues change (e.g. toggling Action/Parentheticals or editing script)
  useEffect(() => {
    if (!enabled) return;
    setCurrentCueIdx((prevIdx) => {
      if (prevIdx < 0) return -1;
      if (cues.length === 0) return -1;
      const targetBlock = activeBlockRef.current;
      if (targetBlock !== null) {
        const mapped = cues.findIndex((c) => c.blockIndex >= targetBlock);
        return mapped >= 0 ? mapped : cues.length - 1;
      }
      return Math.min(prevIdx, cues.length - 1);
    });
  }, [enabled, cues]);

  const characters = useMemo(() => {
    if (!enabled) return [];
    const seen = new Set<string>();
    const list: string[] = [];
    for (const c of cues) {
      if (c.speaker !== "__NARRATOR__" && !seen.has(c.speaker)) {
        seen.add(c.speaker);
        list.push(c.speaker);
      }
    }
    return list;
  }, [enabled, cues]);

  // Auto-cast distinct voices matching the script's language first, falling back to all OS voices
  const effectiveCast = useMemo(() => {
    if (!enabled) return {};
    const langPrefix = (preferredLang || "en").split(/[-_]/)[0].toLowerCase();
    const matching = voices.filter((v) => v.lang.toLowerCase().startsWith(langPrefix));
    const pool = matching.length > 0 ? matching : voices;
    const map: Record<string, VoiceCastConfig> = {};

    const defaultNarratorVoice = pool[0]?.voiceURI ?? "";
    map["__NARRATOR__"] = castOverrides["__NARRATOR__"] ?? {
      voiceURI: defaultNarratorVoice,
      pitch: 0.93,
    };

    characters.forEach((ch, idx) => {
      if (castOverrides[ch]) {
        map[ch] = castOverrides[ch];
      } else {
        const voiceIdx = pool.length > 1 ? (idx + 1) % pool.length : 0;
        map[ch] = {
          voiceURI: pool[voiceIdx]?.voiceURI ?? defaultNarratorVoice,
          pitch: PITCH_CYCLE[(idx + 1) % PITCH_CYCLE.length],
        };
      }
    });

    return map;
  }, [enabled, voices, preferredLang, characters, castOverrides]);
  castMapRef.current = effectiveCast;

  const stop = useCallback(() => {
    speakSeqRef.current += 1;
    playingRef.current = false;
    activeBlockRef.current = null;
    if (speakTimerRef.current !== null) {
      window.clearTimeout(speakTimerRef.current);
      speakTimerRef.current = null;
    }
    if (supported) {
      window.speechSynthesis.cancel();
    }
    setIsPlaying(false);
    setIsPaused(false);
    setCurrentCueIdx(-1);
  }, [supported]);

  const speakCueAt = useCallback(
    (idx: number) => {
      if (!supported) return;
      const list = cuesRef.current;
      if (idx < 0 || idx >= list.length) {
        stop();
        return;
      }
      const seq = ++speakSeqRef.current;
      if (speakTimerRef.current !== null) {
        window.clearTimeout(speakTimerRef.current);
        speakTimerRef.current = null;
      }
      const cue = list[idx];
      activeBlockRef.current = cue.blockIndex;
      playingRef.current = true;
      setIsPlaying(true);
      setIsPaused(false);
      setCurrentCueIdx(idx);
      onActiveBlockChange?.(cue.blockIndex);

      window.speechSynthesis.cancel();
      const utter = new SpeechSynthesisUtterance(cue.text);
      const cfg = castMapRef.current[cue.speaker] ?? castMapRef.current["__NARRATOR__"];
      if (cfg) {
        const matchedVoice = voicesRef.current.find((v) => v.voiceURI === cfg.voiceURI);
        if (matchedVoice) {
          utter.voice = matchedVoice;
          utter.lang = matchedVoice.lang;
        }
        utter.pitch = cue.isParenthetical ? Math.max(0.75, cfg.pitch - 0.08) : cfg.pitch;
      }
      utter.rate = cue.isParenthetical ? Math.min(1.6, rateRef.current * 1.08) : rateRef.current;

      utter.onend = () => {
        if (!playingRef.current || seq !== speakSeqRef.current) return;
        speakCueAt(idx + 1);
      };
      utter.onerror = (ev) => {
        if (seq !== speakSeqRef.current) return;
        if (ev.error === "canceled" || ev.error === "interrupted") return;
        if (playingRef.current) {
          speakCueAt(idx + 1);
        }
      };

      // Defer speak(utter) by 1 macrotask after cancel() to avoid Windows WebView2 SAPI5 dropped-utterance quirk
      speakTimerRef.current = window.setTimeout(() => {
        speakTimerRef.current = null;
        if (!playingRef.current || seq !== speakSeqRef.current) return;
        window.speechSynthesis.speak(utter);
      }, 0);
    },
    [supported, stop, onActiveBlockChange]
  );

  const playFromBlock = useCallback(
    (startBlockIndex: number) => {
      if (!supported || cuesRef.current.length === 0) return;
      if (isPaused && currentCueIdx >= 0 && currentCueIdx < cuesRef.current.length) {
        // Re-speak the paused cue reliably (Windows SAPI5 speechSynthesis.pause()/resume() is broken)
        speakCueAt(currentCueIdx);
        return;
      }
      let targetIdx = cuesRef.current.findIndex((c) => c.blockIndex >= startBlockIndex);
      if (targetIdx < 0) targetIdx = 0;
      speakCueAt(targetIdx);
    },
    [supported, isPaused, currentCueIdx, speakCueAt]
  );

  const pause = useCallback(() => {
    if (!supported || !isPlaying) return;
    speakSeqRef.current += 1;
    playingRef.current = false;
    if (speakTimerRef.current !== null) {
      window.clearTimeout(speakTimerRef.current);
      speakTimerRef.current = null;
    }
    // Use cancel() instead of speechSynthesis.pause() because Windows WebView2 SAPI5 fails to resume after pause()
    window.speechSynthesis.cancel();
    setIsPlaying(false);
    setIsPaused(true);
  }, [supported, isPlaying]);

  const stepNext = useCallback(() => {
    if (cuesRef.current.length === 0) return;
    const next = currentCueIdx < 0 ? 0 : Math.min(cuesRef.current.length - 1, currentCueIdx + 1);
    speakCueAt(next);
  }, [currentCueIdx, speakCueAt]);

  const stepPrev = useCallback(() => {
    if (cuesRef.current.length === 0) return;
    const prev = currentCueIdx <= 0 ? 0 : currentCueIdx - 1;
    speakCueAt(prev);
  }, [currentCueIdx, speakCueAt]);

  const updateCharacterVoice = useCallback((speaker: string, cfg: VoiceCastConfig) => {
    setCastOverrides((prev) => ({ ...prev, [speaker]: cfg }));
  }, []);

  const previewVoice = useCallback(
    (speaker: string, sampleText: string) => {
      if (!supported) return;
      speakSeqRef.current += 1;
      playingRef.current = false;
      activeBlockRef.current = null;
      if (speakTimerRef.current !== null) {
        window.clearTimeout(speakTimerRef.current);
        speakTimerRef.current = null;
      }
      setIsPlaying(false);
      setIsPaused(false);
      setCurrentCueIdx(-1);
      window.speechSynthesis.cancel();
      const seq = speakSeqRef.current;
      const utter = new SpeechSynthesisUtterance(sampleText);
      const cfg = castMapRef.current[speaker];
      if (cfg) {
        const matchedVoice = voicesRef.current.find((v) => v.voiceURI === cfg.voiceURI);
        if (matchedVoice) {
          utter.voice = matchedVoice;
          utter.lang = matchedVoice.lang;
        }
        utter.pitch = cfg.pitch;
      }
      utter.rate = rateRef.current;
      speakTimerRef.current = window.setTimeout(() => {
        speakTimerRef.current = null;
        if (seq !== speakSeqRef.current) return;
        window.speechSynthesis.speak(utter);
      }, 0);
    },
    [supported]
  );

  const activeCue = currentCueIdx >= 0 && currentCueIdx < cues.length ? cues[currentCueIdx] : null;

  return {
    supported,
    voices,
    cues,
    characters,
    effectiveCast,
    isPlaying,
    isPaused,
    rate,
    setRate,
    includeAction,
    setIncludeAction,
    includeParentheticals,
    setIncludeParentheticals,
    currentCueIdx,
    activeCue,
    activeBlockIndex: activeCue ? activeCue.blockIndex : null,
    playFromBlock,
    pause,
    stop,
    stepNext,
    stepPrev,
    updateCharacterVoice,
    previewVoice,
  };
}
