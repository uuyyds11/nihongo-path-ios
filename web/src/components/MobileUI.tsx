import React, { useRef, useState } from "react";
import { Volume2, Gauge, Keyboard, X } from "lucide-react";
import { convertLiveRomaji, finalizeRomaji } from "@/lib/romaji";

export function isTouchMobileDevice(): boolean {
  if (typeof window === "undefined") return false;
  return (
    /iPhone|iPad|iPod|Android/i.test(navigator.userAgent) ||
    navigator.maxTouchPoints > 1
  );
}

export function isStandalonePwa(): boolean {
  if (typeof window === "undefined") return false;
  return (
    window.matchMedia?.("(display-mode: standalone)")?.matches === true ||
    (navigator as any).standalone === true
  );
}

export const MobileCard: React.FC<{
  children: React.ReactNode;
  className?: string;
}> = ({ children, className = "" }) => (
  <section
    className={`rounded-[24px] bg-white p-4 shadow-[0_8px_28px_rgba(15,23,42,0.05)] ring-1 ring-black/[0.04] ${className}`}
  >
    {children}
  </section>
);

export const SegmentedControl: React.FC<{
  options: Array<{ id: string; label: string }>;
  value: string;
  onChange: (id: string) => void;
}> = ({ options, value, onChange }) => (
  <div className="grid auto-cols-fr grid-flow-col gap-1 rounded-2xl bg-stone-200/75 p-1">
    {options.map((opt) => {
      const active = opt.id === value;
      return (
        <button
          key={opt.id}
          type="button"
          onClick={() => onChange(opt.id)}
          className={`min-h-9 rounded-xl px-2 text-xs font-bold transition active:scale-[0.98] ${
            active
              ? "bg-white text-stone-950 shadow-xs"
              : "text-stone-600"
          }`}
        >
          {opt.label}
        </button>
      );
    })}
  </div>
);

export const BottomSheet: React.FC<{
  open: boolean;
  onClose: () => void;
  title?: string;
  children: React.ReactNode;
}> = ({ open, onClose, title, children }) => {
  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex flex-col justify-end bg-black/45 backdrop-blur-[2px]"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="max-h-[82dvh] w-full overflow-y-auto rounded-t-[28px] bg-white px-5 pt-3 pb-[calc(1.5rem+env(safe-area-inset-bottom))] shadow-2xl"
      >
        <div className="mx-auto mb-3 h-1.5 w-10 rounded-full bg-stone-300" />
        {title && (
          <div className="mb-3 flex items-center justify-between border-b border-stone-100 pb-2.5">
            <h3 className="text-base font-bold text-stone-950">{title}</h3>
            <button
              type="button"
              onClick={onClose}
              className="grid size-8 place-items-center rounded-full bg-stone-100 text-stone-500 active:scale-95"
            >
              <X className="size-4" />
            </button>
          </div>
        )}
        {children}
      </div>
    </div>
  );
};

export const MobileAudioBtn: React.FC<{
  audioUrl?: string;
  fallbackText?: string;
  slow?: boolean;
  label?: string;
  onPlayed?: () => void;
}> = ({ audioUrl, fallbackText, slow = false, label, onPlayed }) => {
  const audioRef = useRef<HTMLAudioElement | null>(null);
  const [playing, setPlaying] = useState(false);

  const speakFallback = () => {
    if (!fallbackText || typeof window === "undefined" || !("speechSynthesis" in window)) return;
    window.speechSynthesis.cancel();
    const utter = new SpeechSynthesisUtterance(fallbackText);
    utter.lang = "ja-JP";
    utter.rate = slow ? 0.72 : 0.95;
    utter.onend = () => setPlaying(false);
    utter.onerror = () => setPlaying(false);
    setPlaying(true);
    window.speechSynthesis.speak(utter);
  };

  const handlePlay = () => {
    onPlayed?.();
    if (audioUrl) {
      if (!audioRef.current || audioRef.current.src !== new URL(audioUrl, window.location.origin).href) {
        audioRef.current = new Audio(audioUrl);
      }
      const el = audioRef.current;
      el.currentTime = 0;
      el.playbackRate = slow ? 0.72 : 1.0;
      setPlaying(true);
      el.onended = () => setPlaying(false);
      el.onerror = () => {
        setPlaying(false);
        speakFallback();
      };
      el.play().catch(() => {
        setPlaying(false);
        speakFallback();
      });
    } else {
      speakFallback();
    }
  };

  return (
    <button
      type="button"
      onClick={handlePlay}
      className={`inline-flex min-h-10 items-center gap-1.5 rounded-full px-3.5 py-2 text-xs font-bold transition active:scale-95 ${
        playing
          ? "bg-red-600 text-white shadow-xs"
          : "bg-stone-100 text-stone-800 active:bg-stone-200"
      }`}
    >
      {slow ? <Gauge className="size-3.5" /> : <Volume2 className="size-3.5" />}
      <span>{label ?? (slow ? "慢速" : "发音")}</span>
    </button>
  );
};

/**
 * iOS-safe Input:
 * - Strictly 16px (`text-[16px]`) so iOS Safari never auto-zooms the page!
 * - Touch devices default to native iOS Japanese Kana keyboard (raw mode) with 1-tap Romaji switch!
 */
export const MobileInput: React.FC<{
  value: string;
  onChange: (val: string) => void;
  onSubmit?: (finalVal: string) => void;
  placeholder?: string;
  forceRomajiDefault?: boolean;
}> = ({
  value,
  onChange,
  onSubmit,
  placeholder = "输入日语或开启右侧罗马音直转...",
  forceRomajiDefault,
}) => {
  const [romajiOn, setRomajiOn] = useState<boolean>(
    forceRomajiDefault !== undefined ? forceRomajiDefault : !isTouchMobileDevice()
  );

  const handleChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const raw = e.target.value;
    onChange(romajiOn ? convertLiveRomaji(raw) : raw);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Enter" && onSubmit) {
      e.preventDefault();
      const finalVal = romajiOn ? finalizeRomaji(value) : value;
      if (finalVal !== value) onChange(finalVal);
      onSubmit(finalVal);
    }
  };

  return (
    <div className="relative flex items-center">
      <input
        type="text"
        value={value}
        onChange={handleChange}
        onKeyDown={handleKeyDown}
        placeholder={placeholder}
        autoCapitalize="none"
        autoCorrect="off"
        autoComplete="off"
        spellCheck={false}
        enterKeyHint="done"
        lang="ja"
        className="min-h-12 w-full rounded-2xl bg-stone-100 px-4 pr-26 text-[16px] font-medium text-stone-950 ring-1 ring-black/8 outline-none placeholder:text-[14px] placeholder:text-stone-400 focus:bg-white focus:ring-2 focus:ring-red-600/35"
      />
      <button
        type="button"
        onClick={() => setRomajiOn((v) => !v)}
        className={`absolute right-1.5 inline-flex min-h-9 items-center gap-1 rounded-xl px-2.5 text-[11px] font-bold transition active:scale-95 ${
          romajiOn
            ? "bg-red-50 text-red-700 ring-1 ring-red-600/20"
            : "bg-stone-200/90 text-stone-600"
        }`}
      >
        <Keyboard className="size-3" />
        <span>{romajiOn ? "あ罗马音" : "原生键盘"}</span>
      </button>
    </div>
  );
};
