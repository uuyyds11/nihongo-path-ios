import React, { useMemo, useState } from "react";
import { useSearchParams } from "react-router-dom";
import { CheckCircle2, XCircle, ArrowRight, HelpCircle } from "lucide-react";
import { apiPost, useCachedApi } from "@/lib/api";
import {
  MobileCard,
  SegmentedControl,
  MobileInput,
  MobileAudioBtn,
} from "@/components/MobileUI";
import { PitchAccentBadge } from "@/components/PitchAccentBadge";

export const MobileDrillsPage: React.FC = () => {
  const [searchParams, setSearchParams] = useSearchParams();
  const activeTab = searchParams.get("tab") || "conjugation";

  const setTab = (id: string) => {
    setSearchParams({ tab: id }, { replace: true });
  };

  return (
    <>
      <SegmentedControl
        value={activeTab}
        onChange={setTab}
        options={[
          { id: "conjugation", label: "活用变形" },
          { id: "cloze", label: "语法填空" },
          { id: "kana", label: "五十音" },
          { id: "kanji", label: "汉字拆解" },
        ]}
      />

      {activeTab === "conjugation" && <MobileConjugationDrill />}
      {activeTab === "cloze" && <MobileClozeDrill />}
      {activeTab === "kana" && <MobileKanaDrill />}
      {activeTab === "kanji" && <MobileKanjiDrill />}
    </>
  );
};

const MobileConjugationDrill: React.FC = () => {
  const { data } = useCachedApi("/conjugation");
  const [group, setGroup] = useState("all");
  const [idx, setIdx] = useState(0);
  const [input, setInput] = useState("");
  const [res, setRes] = useState<any | null>(null);

  const words: any[] = data?.words || [];
  const pool = useMemo(() => {
    const out: Array<{ word: any; form: any }> = [];
    for (const w of words) {
      if (group !== "all" && w.group !== group) continue;
      for (const f of w.forms || []) out.push({ word: w, form: f });
    }
    return out;
  }, [words, group]);

  const current = pool.length > 0 ? pool[idx % pool.length] : null;

  const submit = async (val: string) => {
    if (!current || !val.trim()) return;
    const r = await apiPost("/conjugation/answer", {
      wordId: current.word.id,
      formCode: current.form.formCode,
      submitted: val.trim(),
    });
    setRes(r);
  };

  return (
    <MobileCard>
      <div className="no-scrollbar flex gap-1.5 overflow-x-auto pb-2">
        {[
          ["all", "全部"],
          ["godan", "五段"],
          ["ichidan", "一段"],
          ["irregular", "不规则"],
          ["i_adj", "い形"],
          ["na_adj", "な形"],
        ].map(([id, label]) => (
          <button
            key={id}
            type="button"
            onClick={() => {
              setGroup(id);
              setIdx(0);
              setRes(null);
            }}
            className={`shrink-0 rounded-full px-3 py-1 text-xs font-bold ${
              group === id ? "bg-stone-950 text-white" : "bg-stone-100 text-stone-600"
            }`}
          >
            {label}
          </button>
        ))}
      </div>

      {current && (
        <div className="mt-2">
          <div className="flex items-center justify-between">
            <span className="rounded-full bg-red-50 px-2.5 py-0.5 text-[11px] font-bold text-red-700">
              {current.word.groupLabel}
            </span>
            <PitchAccentBadge
              reading={current.word.reading}
              accent={current.word.pitchAccent}
              compact
              showLabel={false}
            />
          </div>

          <div className="my-4 rounded-2xl bg-stone-50 p-4 text-center">
            <p className="text-4xl font-extrabold text-stone-950" lang="ja">
              {current.word.kanji}
            </p>
            <p className="mt-1 text-xs text-stone-500" lang="ja">
              {current.word.reading} · {current.word.meaning}
            </p>
            <span className="mt-3 inline-block rounded-xl bg-white px-3.5 py-1.5 text-xs font-extrabold text-red-600 ring-1 ring-red-600/15">
              变形为 → {current.form.formLabel}
            </span>
          </div>

          {!res ? (
            <div className="grid gap-2.5">
              <MobileInput
                value={input}
                onChange={setInput}
                onSubmit={submit}
                placeholder="输入变形后假名或汉字..."
              />
              <div className="grid grid-cols-[auto_1fr] gap-2">
                <MobileAudioBtn fallbackText={current.word.kanji} label="原形音" />
                <button
                  type="button"
                  disabled={!input.trim()}
                  onClick={() => submit(input)}
                  className="min-h-11 rounded-2xl bg-red-600 text-sm font-extrabold text-white disabled:opacity-40"
                >
                  判定变形
                </button>
              </div>
            </div>
          ) : (
            <div
              className={`rounded-2xl p-3.5 ${
                res.isCorrect ? "bg-emerald-50 text-emerald-950" : "bg-red-50 text-red-950"
              }`}
            >
              <div className="flex items-center justify-between">
                <span className="flex items-center gap-1.5 text-sm font-extrabold" lang="ja">
                  {res.isCorrect ? (
                    <CheckCircle2 className="size-4 text-emerald-600" />
                  ) : (
                    <XCircle className="size-4 text-red-600" />
                  )}
                  {res.expectedKanji}（{res.expectedReading}）
                </span>
                <MobileAudioBtn fallbackText={res.expectedKanji} label="听发音" />
              </div>
              <p className="mt-2 rounded-xl bg-white/85 p-2.5 text-xs text-stone-700">
                {res.ruleNote}
              </p>
              <button
                type="button"
                onClick={() => {
                  setRes(null);
                  setInput("");
                  setIdx((v) => v + 1);
                }}
                className="mt-3 flex min-h-11 w-full items-center justify-center gap-1 rounded-2xl bg-stone-950 text-xs font-extrabold text-white"
              >
                <span>下一题</span>
                <ArrowRight className="size-3.5" />
              </button>
            </div>
          )}
        </div>
      )}
    </MobileCard>
  );
};

const MobileClozeDrill: React.FC = () => {
  const { data } = useCachedApi("/cloze");
  const [idx, setIdx] = useState(0);
  const [input, setInput] = useState("");
  const [hint, setHint] = useState(false);
  const [res, setRes] = useState<any | null>(null);

  const items: any[] = data?.items || [];
  const cur = items.length > 0 ? items[idx % items.length] : null;

  const submit = async (val: string) => {
    if (!cur || !val.trim()) return;
    const r = await apiPost("/cloze/answer", { clozeId: cur.id, submitted: val.trim() });
    setRes(r);
  };

  if (!cur) return null;

  return (
    <MobileCard>
      <div className="flex items-center justify-between">
        <span className="rounded-full bg-stone-950 px-2.5 py-0.5 text-[11px] font-bold text-white">
          {cur.level} 语境填空
        </span>
        <button
          type="button"
          onClick={() => setHint((v) => !v)}
          className="inline-flex items-center gap-1 text-xs font-bold text-stone-500"
        >
          <HelpCircle className="size-3.5" />
          <span>{hint ? "收起提示" : "接续提示"}</span>
        </button>
      </div>

      <div className="my-4 rounded-2xl bg-stone-50 p-4">
        <p className="text-xs font-bold text-red-700">{cur.promptHint}</p>
        <p className="mt-2.5 text-lg font-extrabold leading-relaxed text-stone-950" lang="ja">
          {cur.before}
          <span className="mx-1 border-b-2 border-red-600 px-1.5 text-red-600">
            {res ? res.acceptedAnswers?.[0] : input || "____"}
          </span>
          {cur.after}
        </p>
        {hint && (
          <p className="mt-2 rounded-xl bg-amber-50 p-2.5 text-xs text-amber-950">
            接续：{cur.structure} · {cur.subtleHint}
          </p>
        )}
      </div>

      {!res ? (
        <div className="grid gap-2.5">
          <MobileInput value={input} onChange={setInput} onSubmit={submit} placeholder="填入缺失语法假名..." />
          <button
            type="button"
            disabled={!input.trim()}
            onClick={() => submit(input)}
            className="min-h-11 rounded-2xl bg-red-600 text-sm font-extrabold text-white disabled:opacity-40"
          >
            核对填空
          </button>
        </div>
      ) : (
        <div className={`rounded-2xl p-3.5 ${res.isCorrect ? "bg-emerald-50" : "bg-red-50"}`}>
          <p className="text-xs font-extrabold text-stone-950">
            {res.isCorrect ? "回答正确！" : "参考答案："} {res.acceptedAnswers?.join(" / ")}
          </p>
          <p className="mt-1 text-xs text-stone-600">{res.fullTranslation}</p>
          <p className="mt-2 rounded-xl bg-white/85 p-2.5 text-xs text-stone-700">
            {res.contrastNote}
          </p>
          <button
            type="button"
            onClick={() => {
              setRes(null);
              setInput("");
              setHint(false);
              setIdx((v) => v + 1);
            }}
            className="mt-3 min-h-11 w-full rounded-2xl bg-stone-950 text-xs font-extrabold text-white"
          >
            下一题 →
          </button>
        </div>
      )}
    </MobileCard>
  );
};

const MobileKanaDrill: React.FC = () => {
  const { data, reload } = useCachedApi("/kana");
  const [selectedId, setSelectedId] = useState("kana-a");
  const allKana: any[] = data?.allKana || [];
  const kanaRows: any[] = data?.kanaRows || [];
  const current = allKana.find((k) => k.id === selectedId) || allKana[0];

  return (
    <>
      {current && (
        <MobileCard className="bg-stone-950 text-white">
          <div className="flex items-center justify-between">
            <div>
              <span className="text-[11px] text-stone-400">
                {current.row} · {current.soundType}
              </span>
              <div className="mt-1 flex items-baseline gap-3" lang="ja">
                <span className="text-5xl font-extrabold text-stone-950">{current.hiragana}</span>
                <span className="text-2xl font-bold text-stone-500">
                  {current.katakana} · {current.romaji}
                </span>
              </div>
              <p className="mt-1 text-xs text-stone-600">{current.mouthShape || current.hint}</p>
            </div>
            <div className="flex flex-col gap-2">
              <MobileAudioBtn
                audioUrl={`/audio/kana/${current.audioKey || current.id}.mp3`}
                fallbackText={current.hiragana}
                label="听发音"
              />
              <button
                type="button"
                onClick={async () => {
                  await apiPost("/practice/kana-mode", {
                    itemId: current.id,
                    mode: "recognition",
                    direction: "hiragana_to_romaji",
                    isCorrect: true,
                    submittedAnswer: current.romaji,
                  });
                  await reload();
                }}
                className="rounded-full bg-red-600 px-3 py-1.5 text-[11px] font-bold text-white active:scale-95"
              >
                标记已熟记
              </button>
            </div>
          </div>
        </MobileCard>
      )}

      <MobileCard>
        <p className="mb-2.5 text-xs font-extrabold text-stone-950">点选任意假名听示范发音</p>
        <div className="grid gap-2">
          {kanaRows.map((row: any) => (
            <div key={row.name} className="grid grid-cols-[42px_1fr] items-center gap-1.5">
              <span className="text-[11px] font-bold text-stone-400">{row.name}</span>
              <div className="grid grid-cols-5 gap-1.5">
                {row.items.map((it: any) => {
                  const sel = it.id === current?.id;
                  return (
                    <button
                      key={it.id}
                      type="button"
                      onClick={() => setSelectedId(it.id)}
                      className={`flex flex-col items-center rounded-xl py-2 transition active:scale-95 ${
                        sel
                          ? "bg-stone-950 text-white"
                          : "bg-stone-50 text-stone-900 ring-1 ring-black/[0.04]"
                      }`}
                    >
                      <span className="text-base font-extrabold" lang="ja">
                        {it.hiragana}
                      </span>
                      <span className="text-[9px] opacity-65">{it.romaji}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          ))}
        </div>
      </MobileCard>
    </>
  );
};

const MobileKanjiDrill: React.FC = () => {
  const { data } = useCachedApi("/kanji");
  const [idx, setIdx] = useState(0);
  const list: any[] = data?.kanji || [];
  const k = list[idx % Math.max(1, list.length)];
  if (!k) return null;

  return (
    <MobileCard>
      <div className="no-scrollbar flex gap-1.5 overflow-x-auto pb-2.5">
        {list.map((item, i) => (
          <button
            key={item.id}
            type="button"
            onClick={() => setIdx(i)}
            className={`size-10 shrink-0 rounded-xl text-base font-extrabold ${
              i === idx ? "bg-stone-950 text-white" : "bg-stone-100 text-stone-800"
            }`}
            lang="ja"
          >
            {item.character}
          </button>
        ))}
      </div>

      <div className="mt-2 flex items-center gap-4 border-b border-stone-100 pb-3">
        <div className="grid size-18 shrink-0 place-items-center rounded-2xl bg-stone-950 text-4xl font-extrabold text-white" lang="ja">
          {k.character}
        </div>
        <div>
          <span className="rounded bg-red-50 px-2 py-0.5 text-[10px] font-bold text-red-700">
            {k.level} · {k.strokeCount} 画 · 部首 {k.radical}
          </span>
          <h3 className="mt-1 text-base font-extrabold text-stone-950">{k.meaning}</h3>
          <p className="text-xs text-stone-500" lang="ja">
            音：{k.onyomi?.join("/")} · 训：{k.kunyomi?.join("/")}
          </p>
        </div>
      </div>

      <div className="mt-3 rounded-2xl bg-stone-50 p-3 text-xs leading-relaxed text-stone-700">
        <p className="font-bold text-stone-950">构件拆解：{k.components?.join(" + ")}</p>
        <p className="mt-1">{k.mnemonic}</p>
      </div>

      <div className="mt-3 grid gap-2">
        {(k.vocab || []).map((v: any, vi: number) => (
          <div
            key={vi}
            className="flex items-center justify-between rounded-2xl bg-stone-50 px-3 py-2.5"
          >
            <div>
              <div className="flex items-center gap-2">
                <span className="text-sm font-extrabold text-stone-950" lang="ja">
                  {v.surface}
                </span>
                <MobileAudioBtn fallbackText={v.surface} label="发音" />
              </div>
              <p className="text-[11px] text-stone-500">{v.meaning}</p>
            </div>
            <PitchAccentBadge reading={v.reading} accent={v.accent} compact showLabel={false} />
          </div>
        ))}
      </div>
    </MobileCard>
  );
};
