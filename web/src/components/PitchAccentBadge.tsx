import React from "react";

const SMALL_YOOON = new Set(["ゃ", "ゅ", "ょ", "ぁ", "ぃ", "ぅ", "ぇ", "ぉ", "ャ", "ュ", "ョ", "ァ", "ィ", "ゥ", "ェ", "ォ"]);

export function splitMorae(reading: string): string[] {
  const clean = reading.trim();
  const morae: string[] = [];
  for (const ch of clean) {
    if (SMALL_YOOON.has(ch) && morae.length > 0) {
      morae[morae.length - 1] += ch;
    } else {
      morae.push(ch);
    }
  }
  return morae;
}

export function pitchPatternLabel(accent: number, moraCount: number): string {
  if (accent === 0) return "[0] 平板型";
  if (accent === 1) return "[1] 头高型";
  if (accent >= moraCount) return `[${accent}] 尾高型`;
  return `[${accent}] 中高型`;
}

export function computeMoraHeights(moraCount: number, accent: number): number[] {
  // Returns array of length (moraCount + 1) including trailing particle (が) pitch!
  // 1 = high, 0 = low
  const len = moraCount + 1;
  const h: number[] = new Array(len).fill(0);
  if (moraCount === 0) return [];

  if (accent === 0) {
    // Heiban: Low -> High -> stays High on particle
    h[0] = 0;
    for (let i = 1; i < len; i++) h[i] = 1;
  } else if (accent === 1) {
    // Atamadaka: High -> Low -> stays Low
    h[0] = 1;
    for (let i = 1; i < len; i++) h[i] = 0;
  } else {
    // Nakadaka / Odaka: Low -> High up to accent index (1-based) -> drops to Low
    h[0] = 0;
    for (let i = 1; i < len; i++) {
      h[i] = i < accent ? 1 : 0;
    }
  }
  return h;
}

export const PitchAccentBadge: React.FC<{
  reading: string;
  accent: number | null | undefined;
  showLabel?: boolean;
  compact?: boolean;
}> = ({ reading, accent, showLabel = true, compact = false }) => {
  if (accent === null || accent === undefined || !reading) return null;
  const morae = splitMorae(reading);
  if (morae.length === 0) return null;

  const heights = computeMoraHeights(morae.length, accent);
  const stepX = compact ? 20 : 24;
  const padX = 12;
  const yHigh = 8;
  const yLow = 22;
  const width = padX * 2 + morae.length * stepX;
  const points = heights.map((h, idx) => ({
    x: padX + idx * stepX,
    y: h === 1 ? yHigh : yLow,
    isParticle: idx === morae.length,
  }));

  const pathD = points
    .map((pt, i) => `${i === 0 ? "M" : "L"} ${pt.x} ${pt.y}`)
    .join(" ");

  return (
    <span className="inline-flex items-center gap-2 rounded-xl bg-stone-100/90 px-2.5 py-1 ring-1 ring-black/5">
      <span className=" inline-flex flex-col items-center">
        <svg width={width} height={28} className="overflow-visible">
          <path
            d={pathD}
            fill="none"
            stroke="#dc2626"
            strokeWidth={2}
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          {points.map((pt, i) => (
            <circle
              key={i}
              cx={pt.x}
              cy={pt.y}
              r={pt.isParticle ? 3 : 3.4}
              fill={pt.isParticle ? "#ffffff" : "#dc2626"}
              stroke="#dc2626"
              strokeWidth={1.6}
            />
          ))}
        </svg>
        <span
          className="flex text-[11px] font-medium leading-none text-stone-700"
          style={{ paddingLeft: 4 }}
        >
          {morae.map((m, idx) => (
            <span
              key={idx}
              style={{ width: stepX }}
              className="text-center"
              lang="ja"
            >
              {m}
            </span>
          ))}
          <span
            style={{ width: stepX }}
            className="text-center text-[10px] text-stone-400"
            title="后续助词音高走向"
          >
            が
          </span>
        </span>
      </span>
      {showLabel && (
        <span className="text-[11px] font-semibold text-stone-600">
          {pitchPatternLabel(accent, morae.length)}
        </span>
      )}
    </span>
  );
};
